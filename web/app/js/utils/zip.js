const EOCD_SIGNATURE = 0x06054b50;
const CEN_SIGNATURE = 0x02014b50;
const LOC_SIGNATURE = 0x04034b50;

const METHOD_STORED = 0;
const METHOD_DEFLATE = 8;

const textDecoder = new TextDecoder('utf-8');

/**
 * Normalizes a directory path to a leading-slash path (e.g. "/" or "/effects").
 */
export function normalizeTargetDir(dirPath) {
  const raw = String(dirPath ?? '').trim().replace(/\\/g, '/');
  if (!raw || raw === '/') return '/';
  const parts = [];
  for (const segment of raw.split('/')) {
    if (!segment || segment === '.') continue;
    if (segment === '..') {
      throw new Error(`Invalid target directory "${dirPath}": ".." is not allowed.`);
    }
    parts.push(segment);
  }
  return parts.length === 0 ? '/' : `/${parts.join('/')}`;
}

/**
 * Resolves a ZIP entry path against a normalized target directory.
 * Returns `null` if the entry should be skipped (e.g. directory or macOS metadata).
 */
export function resolveZipEntryPath(entryName, targetDir = '/') {
  const rawName = String(entryName ?? '').replace(/\\/g, '/');
  if (!rawName || rawName.endsWith('/')) return null;

  const segments = [];
  for (const part of rawName.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') {
      throw new Error(`Unsafe ZIP entry path "${entryName}".`);
    }
    segments.push(part);
  }
  if (segments.length === 0) return null;

  if (segments[0] === '__MACOSX' || segments[segments.length - 1].startsWith('._')) {
    return null;
  }

  const baseDir = normalizeTargetDir(targetDir);
  const relPath = segments.join('/');
  return baseDir === '/' ? `/${relPath}` : `${baseDir}/${relPath}`;
}

async function inflateRaw(compressedBytes) {
  if (typeof DecompressionStream === 'undefined') {
    throw new Error('DecompressionStream is not supported in this browser.');
  }
  const ds = new DecompressionStream('deflate-raw');
  const writer = ds.writable.getWriter();
  const writePromise = writer.write(compressedBytes).then(() => writer.close());

  const reader = ds.readable.getReader();
  const chunks = [];
  let totalLength = 0;
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    if (value?.byteLength) {
      chunks.push(value);
      totalLength += value.byteLength;
    }
  }
  await writePromise;

  const output = new Uint8Array(totalLength);
  let offset = 0;
  for (const chunk of chunks) {
    output.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return output;
}

function findEndOfCentralDirectory(bytes, view) {
  const minEocdSize = 22;
  if (bytes.byteLength < minEocdSize) {
    throw new Error('File is too small to be a valid ZIP archive.');
  }
  const maxCommentLength = 0xffff;
  const searchStart = Math.max(0, bytes.byteLength - minEocdSize - maxCommentLength);
  for (let offset = bytes.byteLength - minEocdSize; offset >= searchStart; offset--) {
    if (view.getUint32(offset, true) === EOCD_SIGNATURE) {
      const commentLength = view.getUint16(offset + 20, true);
      if (offset + minEocdSize + commentLength === bytes.byteLength) {
        return offset;
      }
    }
  }
  throw new Error('Invalid ZIP archive: End of Central Directory record not found.');
}

/**
 * Extracts all file entries from a ZIP archive buffer and resolves their paths
 * relative to `targetDir`.
 *
 * @param {ArrayBuffer | Uint8Array} buffer
 * @param {string} targetDir
 * @returns {Promise<Array<{ path: string, data: Uint8Array }>>}
 */
export async function extractZipArchive(buffer, targetDir = '/') {
  const bytes = buffer instanceof Uint8Array ? buffer : new Uint8Array(buffer);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

  const eocdOffset = findEndOfCentralDirectory(bytes, view);
  const diskNumber = view.getUint16(eocdOffset + 4, true);
  const cdDiskNumber = view.getUint16(eocdOffset + 6, true);
  if (diskNumber !== 0 || cdDiskNumber !== 0) {
    throw new Error('Multi-disk ZIP archives are not supported.');
  }

  const totalEntries = view.getUint16(eocdOffset + 10, true);
  const cdSize = view.getUint32(eocdOffset + 12, true);
  const cdOffset = view.getUint32(eocdOffset + 16, true);

  if (totalEntries === 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff) {
    throw new Error('ZIP64 archives are not supported.');
  }
  if (cdOffset + cdSize > bytes.byteLength) {
    throw new Error('Invalid ZIP archive: Central Directory exceeds archive bounds.');
  }

  const normalizedDir = normalizeTargetDir(targetDir);
  const files = [];
  let cursor = cdOffset;

  for (let i = 0; i < totalEntries; i++) {
    if (cursor + 46 > bytes.byteLength) {
      throw new Error('Invalid ZIP archive: truncated Central Directory header.');
    }
    const sig = view.getUint32(cursor, true);
    if (sig !== CEN_SIGNATURE) {
      throw new Error('Invalid ZIP archive: bad Central Directory file header signature.');
    }

    const flags = view.getUint16(cursor + 8, true);
    if ((flags & 0x01) !== 0) {
      throw new Error('Encrypted ZIP archives are not supported.');
    }

    const compressionMethod = view.getUint16(cursor + 10, true);
    const compressedSize = view.getUint32(cursor + 20, true);
    const uncompressedSize = view.getUint32(cursor + 24, true);
    const fileNameLen = view.getUint16(cursor + 28, true);
    const extraLen = view.getUint16(cursor + 30, true);
    const commentLen = view.getUint16(cursor + 32, true);
    const externalAttrs = view.getUint32(cursor + 38, true);
    const localHeaderOffset = view.getUint32(cursor + 42, true);

    const nameStart = cursor + 46;
    const nameEnd = nameStart + fileNameLen;
    if (nameEnd + extraLen + commentLen > bytes.byteLength) {
      throw new Error('Invalid ZIP archive: Central Directory entry exceeds archive bounds.');
    }

    const entryName = textDecoder.decode(bytes.subarray(nameStart, nameEnd));
    cursor = nameEnd + extraLen + commentLen;

    // External MS-DOS directory attribute bit (0x10) or trailing slash
    const isDirectory = (externalAttrs & 0x10) !== 0 || entryName.endsWith('/');
    if (isDirectory) continue;

    const targetPath = resolveZipEntryPath(entryName, normalizedDir);
    if (!targetPath) continue;

    if (localHeaderOffset + 30 > bytes.byteLength) {
      throw new Error(`Invalid ZIP archive: local header for "${entryName}" is out of bounds.`);
    }
    if (view.getUint32(localHeaderOffset, true) !== LOC_SIGNATURE) {
      throw new Error(`Invalid ZIP archive: bad local file header signature for "${entryName}".`);
    }

    const localNameLen = view.getUint16(localHeaderOffset + 26, true);
    const localExtraLen = view.getUint16(localHeaderOffset + 28, true);
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen;
    const dataEnd = dataStart + compressedSize;
    if (dataEnd > bytes.byteLength) {
      throw new Error(`Invalid ZIP archive: data for "${entryName}" exceeds archive bounds.`);
    }

    const rawSlice = bytes.subarray(dataStart, dataEnd);
    let data;
    if (compressionMethod === METHOD_STORED) {
      data = rawSlice.slice();
    } else if (compressionMethod === METHOD_DEFLATE) {
      data = await inflateRaw(rawSlice);
    } else {
      throw new Error(
        `Unsupported compression method (${compressionMethod}) for "${entryName}". Only Store (0) and Deflate (8) are supported.`,
      );
    }

    if (data.byteLength !== uncompressedSize) {
      throw new Error(
        `Decompressed size mismatch for "${entryName}" (expected ${uncompressedSize} B, got ${data.byteLength} B).`,
      );
    }

    files.push({ path: targetPath, data });
  }

  return files;
}
