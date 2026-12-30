//! Hosts a single BLED effect `.wasm` module in the browser,
//! implementing the same ABI (see `bled_core::effect::abi`) the firmware's effect runtime provides.

use js_sys::{ArrayBuffer, Function, Object, Reflect, Uint8Array, WebAssembly};
use std::{any::Any, cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

const EFFECT_MANIFEST_SECTION_NAME: &str = bled_core::effect::abi::EFFECT_MANIFEST_SECTION_NAME;
const FILE_CHUNK_SIZE: usize = bled_core::effect::abi::FILE_CHUNK_SIZE;

/// The simulator's in-memory filesystem, shared between the device and every effect instance's file-reading host imports.
pub type SharedFiles = Rc<RefCell<BTreeMap<String, Vec<u8>>>>;

fn describe_js_error(error: JsValue) -> String {
    error
        .as_string()
        .or_else(|| Reflect::get(&error, &"message".into()).ok()?.as_string())
        .unwrap_or_else(|| "unknown WebAssembly error".to_string())
}

fn call_i32_0(f: &Function) -> Result<i32, String> {
    let result = f.call0(&JsValue::NULL).map_err(describe_js_error)?;
    result
        .as_f64()
        .map(|v| v as i32)
        .ok_or_else(|| "expected a numeric result".to_string())
}

fn call_i32_1(f: &Function, arg: i32) -> Result<i32, String> {
    let result = f
        .call1(&JsValue::NULL, &JsValue::from_f64(f64::from(arg)))
        .map_err(describe_js_error)?;
    result
        .as_f64()
        .map(|v| v as i32)
        .ok_or_else(|| "expected a numeric result".to_string())
}

fn array_buffer_of(memory: &WebAssembly::Memory) -> Result<ArrayBuffer, String> {
    memory
        .buffer()
        .dyn_into()
        .map_err(|_| "effect memory is not an ArrayBuffer".to_string())
}

fn read_guest_memory(memory: &WebAssembly::Memory, ptr: u32, len: u32) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; len as usize];
    read_guest_memory_into(memory, ptr, len, &mut out)?;
    Ok(out)
}

fn read_guest_memory_into(
    memory: &WebAssembly::Memory,
    ptr: u32,
    len: u32,
    out: &mut [u8],
) -> Result<(), String> {
    let buffer = array_buffer_of(memory)?;
    let end = ptr
        .checked_add(len)
        .ok_or("effect buffer offset overflows")?;
    if end > buffer.byte_length() {
        return Err("effect buffer exceeds guest memory bounds".to_string());
    }
    if out.len() < len as usize {
        return Err("destination buffer is too small for the guest buffer".to_string());
    }
    Uint8Array::new_with_byte_offset_and_length(&buffer, ptr, len)
        .copy_to(&mut out[..len as usize]);
    Ok(())
}

fn write_guest_memory(memory: &WebAssembly::Memory, ptr: u32, data: &[u8]) -> Result<(), String> {
    let buffer = array_buffer_of(memory)?;
    let len = u32::try_from(data.len()).map_err(|_| "data is too large to write".to_string())?;
    let end = ptr
        .checked_add(len)
        .ok_or("effect buffer offset overflows")?;
    if end > buffer.byte_length() {
        return Err("effect buffer exceeds guest memory bounds".to_string());
    }
    Uint8Array::new_with_byte_offset_and_length(&buffer, ptr, len).copy_from(data);
    Ok(())
}

fn random_i64() -> i64 {
    let mut bytes = [0u8; 8];
    if let Some(crypto) = web_sys::window().and_then(|window| window.crypto().ok()) {
        let _ = crypto.get_random_values_with_u8_array(&mut bytes);
    }
    i64::from_le_bytes(bytes)
}

/// A loaded, running effect WASM instance.
pub struct EffectInstance {
    memory: WebAssembly::Memory,
    fn_next_frame_time: Function,
    fn_render: Function,
    fn_frame_ptr: Function,
    fn_frame_len: Function,
    fn_command_ptr: Function,
    fn_command_len: Function,
    fn_parameter_ptr: Function,
    fn_parameter_len: Function,
    manifest_bytes: Vec<u8>,
    active: bool,
    // Keeps the host import closures alive for the instance's lifetime;
    // dropping them would leave the guest calling into freed closures.
    _closures: Vec<Box<dyn Any>>,
}

impl EffectInstance {
    /// Compiles and instantiates an effect module,
    /// providing it the host imports it needs (fixture config, entropy, file access) and running its `bled_init`.
    pub async fn load(
        wasm_bytes: &[u8],
        fixture_config: Vec<u8>,
        files: SharedFiles,
    ) -> Result<Self, String> {
        let compiled = JsFuture::from(WebAssembly::compile(&Uint8Array::from(wasm_bytes).into()))
            .await
            .map_err(describe_js_error)?;
        let module: WebAssembly::Module = compiled.unchecked_into();

        let sections = WebAssembly::Module::custom_sections(&module, EFFECT_MANIFEST_SECTION_NAME);
        if sections.length() != 1 {
            return Err(format!(
                "effect must have exactly one \"{EFFECT_MANIFEST_SECTION_NAME}\" custom section (found {})",
                sections.length()
            ));
        }
        let manifest_bytes = Uint8Array::new(&sections.get(0)).to_vec();

        let memory_slot: Rc<RefCell<Option<WebAssembly::Memory>>> = Rc::new(RefCell::new(None));
        let file_chunk: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
        let config_bytes = Rc::new(fixture_config);
        let mut closures: Vec<Box<dyn Any>> = Vec::new();

        let size_closure = {
            let config_bytes = config_bytes.clone();
            Closure::wrap(Box::new(move || config_bytes.len() as i32) as Box<dyn FnMut() -> i32>)
        };

        let read_config_closure = {
            let config_bytes = config_bytes.clone();
            let memory_slot = memory_slot.clone();
            Closure::wrap(Box::new(move |dest_ptr: i32| -> i32 {
                let Some(memory) = memory_slot.borrow().clone() else {
                    return -1;
                };
                match write_guest_memory(&memory, dest_ptr as u32, &config_bytes) {
                    Ok(()) => config_bytes.len() as i32,
                    Err(_) => -1,
                }
            }) as Box<dyn FnMut(i32) -> i32>)
        };

        let entropy_closure = Closure::wrap(Box::new(random_i64) as Box<dyn FnMut() -> i64>);

        let load_chunk_closure = {
            let memory_slot = memory_slot.clone();
            let files = files.clone();
            let file_chunk = file_chunk.clone();
            Closure::wrap(
                Box::new(move |path_ptr: i32, path_len: i32, offset: i32| -> i32 {
                    file_chunk.borrow_mut().clear();
                    let Some(memory) = memory_slot.borrow().clone() else {
                        return -1;
                    };
                    if offset < 0 || path_len <= 0 {
                        return -2;
                    }
                    let Ok(path_bytes) =
                        read_guest_memory(&memory, path_ptr as u32, path_len as u32)
                    else {
                        return -2;
                    };
                    let Ok(path_str) = core::str::from_utf8(&path_bytes) else {
                        return -2;
                    };
                    let normalized = super::path::normalize(path_str);
                    let files = files.borrow();
                    let Some(file_bytes) = files.get(&normalized) else {
                        return -3;
                    };
                    let offset = offset as usize;
                    if offset >= file_bytes.len() {
                        return 0;
                    }
                    let end = (offset + FILE_CHUNK_SIZE).min(file_bytes.len());
                    let chunk = file_bytes[offset..end].to_vec();
                    let len = chunk.len() as i32;
                    *file_chunk.borrow_mut() = chunk;
                    len
                }) as Box<dyn FnMut(i32, i32, i32) -> i32>,
            )
        };

        let read_chunk_closure = {
            let memory_slot = memory_slot.clone();
            let file_chunk = file_chunk.clone();
            Closure::wrap(Box::new(move |dest_ptr: i32| -> i32 {
                let Some(memory) = memory_slot.borrow().clone() else {
                    return -1;
                };
                let chunk = file_chunk.borrow();
                match write_guest_memory(&memory, dest_ptr as u32, &chunk) {
                    Ok(()) => chunk.len() as i32,
                    Err(_) => -2,
                }
            }) as Box<dyn FnMut(i32) -> i32>)
        };

        let bled_imports = Object::new();
        Reflect::set(
            &bled_imports,
            &"bled_fixture_config_size".into(),
            size_closure.as_ref().unchecked_ref(),
        )
        .map_err(describe_js_error)?;
        Reflect::set(
            &bled_imports,
            &"bled_fixture_config_read".into(),
            read_config_closure.as_ref().unchecked_ref(),
        )
        .map_err(describe_js_error)?;
        Reflect::set(
            &bled_imports,
            &"bled_entropy".into(),
            entropy_closure.as_ref().unchecked_ref(),
        )
        .map_err(describe_js_error)?;
        Reflect::set(
            &bled_imports,
            &"bled_file_load_chunk".into(),
            load_chunk_closure.as_ref().unchecked_ref(),
        )
        .map_err(describe_js_error)?;
        Reflect::set(
            &bled_imports,
            &"bled_file_read_chunk".into(),
            read_chunk_closure.as_ref().unchecked_ref(),
        )
        .map_err(describe_js_error)?;

        closures.push(Box::new(size_closure));
        closures.push(Box::new(read_config_closure));
        closures.push(Box::new(entropy_closure));
        closures.push(Box::new(load_chunk_closure));
        closures.push(Box::new(read_chunk_closure));

        let imports = Object::new();
        Reflect::set(&imports, &"bled".into(), &bled_imports).map_err(describe_js_error)?;

        let instantiated = JsFuture::from(WebAssembly::instantiate_module(&module, &imports))
            .await
            .map_err(describe_js_error)?;
        let instance: WebAssembly::Instance = instantiated.unchecked_into();
        let exports = instance.exports();

        let memory: WebAssembly::Memory = Reflect::get(&exports, &"memory".into())
            .map_err(describe_js_error)?
            .dyn_into()
            .map_err(|_| "effect module does not export linear memory".to_string())?;
        *memory_slot.borrow_mut() = Some(memory.clone());

        let get_fn = |name: &str| -> Result<Function, String> {
            Reflect::get(&exports, &JsValue::from_str(name))
                .map_err(|_| format!("effect module is missing required export \"{name}\""))?
                .dyn_into::<Function>()
                .map_err(|_| format!("effect export \"{name}\" is not a function"))
        };

        let fn_abi_version = get_fn("bled_abi_version")?;
        let fn_init = get_fn("bled_init")?;
        let fn_next_frame_time = get_fn("bled_next_frame_time")?;
        let fn_render = get_fn("bled_render")?;
        let fn_frame_ptr = get_fn("bled_frame_ptr")?;
        let fn_frame_len = get_fn("bled_frame_len")?;
        let fn_command_ptr = get_fn("bled_command_ptr")?;
        let fn_command_len = get_fn("bled_command_len")?;
        let fn_parameter_ptr = get_fn("bled_parameter_ptr")?;
        let fn_parameter_len = get_fn("bled_parameter_len")?;

        let abi_version = call_i32_0(&fn_abi_version)?;
        let expected_abi_version = bled_core::effect::abi::VERSION;
        if abi_version != expected_abi_version {
            return Err(format!(
                "unsupported effect ABI version: {abi_version} (expected {expected_abi_version})"
            ));
        }

        let init_result = call_i32_0(&fn_init)?;
        if init_result != 0 {
            let reason = match init_result {
                -1 => "OtherError",
                -2 => "ConfigParseError",
                -3 => "FrameBufferError",
                other => {
                    return Err(format!(
                        "effect initialization failed with unknown result {other}"
                    ));
                }
            };
            return Err(format!("effect initialization failed: {reason}"));
        }

        Ok(Self {
            memory,
            fn_next_frame_time,
            fn_render,
            fn_frame_ptr,
            fn_frame_len,
            fn_command_ptr,
            fn_command_len,
            fn_parameter_ptr,
            fn_parameter_len,
            manifest_bytes,
            active: true,
            _closures: closures,
        })
    }

    pub fn manifest_bytes(&self) -> &[u8] {
        &self.manifest_bytes
    }

    fn ensure_active(&self) -> Result<(), String> {
        if self.active {
            Ok(())
        } else {
            Err("effect instance is inactive".to_string())
        }
    }

    fn fail<T>(&mut self, error: String) -> Result<T, String> {
        self.active = false;
        Err(error)
    }

    fn read_buffer(&mut self, ptr_fn: &Function, len_fn: &Function) -> Result<Vec<u8>, String> {
        self.ensure_active()?;
        let ptr = match call_i32_0(ptr_fn) {
            Ok(ptr) => ptr as u32,
            Err(error) => return self.fail(error),
        };
        let len = match call_i32_0(len_fn) {
            Ok(len) if len >= 0 => len as u32,
            Ok(len) => {
                return self.fail(format!("effect returned a negative buffer length ({len})"));
            }
            Err(error) => return self.fail(error),
        };
        match read_guest_memory(&self.memory, ptr, len) {
            Ok(bytes) => Ok(bytes),
            Err(error) => self.fail(error),
        }
    }

    fn write_buffer(
        &mut self,
        ptr_fn: &Function,
        len_fn: &Function,
        data: &[u8],
    ) -> Result<(), String> {
        self.ensure_active()?;
        let ptr = match call_i32_0(ptr_fn) {
            Ok(ptr) => ptr as u32,
            Err(error) => return self.fail(error),
        };
        let len = match call_i32_0(len_fn) {
            Ok(len) if len >= 0 => len as u32,
            Ok(len) => {
                return self.fail(format!("effect returned a negative buffer length ({len})"));
            }
            Err(error) => return self.fail(error),
        };
        if data.len() as u32 > len {
            return Err(format!(
                "buffer write length ({}) exceeds guest buffer size ({len})",
                data.len()
            ));
        }
        match write_guest_memory(&self.memory, ptr, data) {
            Ok(()) => Ok(()),
            Err(error) => self.fail(error),
        }
    }

    /// Reads the guest's frame buffer into `out`, requiring the guest's frame
    /// length to match `out` exactly.
    ///
    /// The buffer descriptor is queried once and validated before any bytes are
    /// copied, so a guest reporting two different lengths cannot corrupt `out`
    /// (which would abort the whole page on wasm32).
    /// Copies straight into the destination, avoiding an intermediate allocation
    /// on the per-frame path.
    pub fn read_frame_into(&mut self, out: &mut [u8]) -> Result<(), String> {
        self.ensure_active()?;
        let ptr = match call_i32_0(&self.fn_frame_ptr) {
            Ok(ptr) => ptr as u32,
            Err(error) => return self.fail(error),
        };
        let len = match call_i32_0(&self.fn_frame_len) {
            Ok(len) if len >= 0 => len as u32,
            Ok(len) => {
                return self.fail(format!("effect returned a negative frame length ({len})"));
            }
            Err(error) => return self.fail(error),
        };
        if len as usize != out.len() {
            return Err(format!(
                "effect frame size ({len} B) does not match the destination buffer size ({} B)",
                out.len()
            ));
        }
        match read_guest_memory_into(&self.memory, ptr, len, out) {
            Ok(()) => Ok(()),
            Err(error) => self.fail(error),
        }
    }

    pub fn read_command_data(&mut self) -> Result<Vec<u8>, String> {
        let ptr_fn = self.fn_command_ptr.clone();
        let len_fn = self.fn_command_len.clone();
        self.read_buffer(&ptr_fn, &len_fn)
    }

    pub fn write_command_data(&mut self, data: &[u8]) -> Result<(), String> {
        let ptr_fn = self.fn_command_ptr.clone();
        let len_fn = self.fn_command_len.clone();
        self.write_buffer(&ptr_fn, &len_fn, data)
    }

    pub fn read_parameter_data(&mut self) -> Result<Vec<u8>, String> {
        let ptr_fn = self.fn_parameter_ptr.clone();
        let len_fn = self.fn_parameter_len.clone();
        self.read_buffer(&ptr_fn, &len_fn)
    }

    pub fn write_parameter_data(&mut self, data: &[u8]) -> Result<(), String> {
        let ptr_fn = self.fn_parameter_ptr.clone();
        let len_fn = self.fn_parameter_len.clone();
        self.write_buffer(&ptr_fn, &len_fn, data)
    }

    /// The timestamp, in milliseconds, the effect wants its next frame rendered at.
    pub fn next_frame_time(&mut self) -> Result<i32, String> {
        self.ensure_active()?;
        match call_i32_0(&self.fn_next_frame_time) {
            Ok(time_ms) if time_ms >= 0 => Ok(time_ms),
            Ok(time_ms) => self.fail(format!("invalid next_frame_time ({time_ms})")),
            Err(error) => self.fail(error),
        }
    }

    /// Renders a frame at `time_ms`.
    /// Returns `-1` (error), `0` (unchanged), or `1` (changed; the frame buffer should be read via [`Self::read_frame_into`]).
    pub fn render(&mut self, time_ms: i32) -> Result<i32, String> {
        self.ensure_active()?;
        match call_i32_1(&self.fn_render, time_ms) {
            Ok(result @ (-1..=1)) => Ok(result),
            Ok(result) => self.fail(format!("invalid render result ({result})")),
            Err(error) => self.fail(error),
        }
    }
}
