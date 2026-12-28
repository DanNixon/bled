//! Path normalization for the simulator's in-memory filesystem.

/// Normalizes `path` to an absolute, `.`/`..`-resolved, leading-slash path.
pub fn normalize(path: &str) -> String {
    let mut resolved: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                resolved.pop();
            }
            part => resolved.push(part),
        }
    }
    format!("/{}", resolved.join("/"))
}

/// Resolves `target` against `base_file_path`'s directory, unless `target` is already absolute.
pub fn resolve_relative(base_file_path: &str, target: &str) -> String {
    let target = target.trim();
    if target.starts_with('/') {
        return normalize(target);
    }
    let base = normalize(base_file_path);
    let dir = match base.rfind('/') {
        Some(0) | None => String::new(),
        Some(index) => base[..index].to_string(),
    };
    normalize(&format!("{dir}/{target}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_collapses_dot_and_double_slashes() {
        assert_eq!(normalize("/"), "/");
        assert_eq!(normalize(""), "/");
        assert_eq!(normalize("/effects//demo/./a.wasm"), "/effects/demo/a.wasm");
    }

    #[test]
    fn normalize_resolves_parent_references() {
        assert_eq!(normalize("/effects/demo/../a.wasm"), "/effects/a.wasm");
        assert_eq!(normalize("/effects/../../a.wasm"), "/a.wasm");
    }

    #[test]
    fn resolve_relative_keeps_absolute_targets() {
        assert_eq!(
            resolve_relative("/effects/preset.json", "/other.wasm"),
            "/other.wasm"
        );
    }

    #[test]
    fn resolve_relative_joins_against_the_base_dir() {
        assert_eq!(
            resolve_relative("/effects/demo/preset.json", "effect.wasm"),
            "/effects/demo/effect.wasm"
        );
        assert_eq!(
            resolve_relative("/preset.json", "effect.wasm"),
            "/effect.wasm"
        );
    }
}
