pub mod claude_code;
pub mod codex;
#[cfg(test)]
mod codex_tests;
pub mod open_code;

use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub path: PathBuf,
    pub fields: Vec<String>,
    pub remove: bool,
}

pub struct Change {
    pub preview: Preview,
    expected: Option<Vec<u8>>,
    replacement: Option<Vec<u8>>,
}

impl Change {
    pub fn apply(self) -> Result<(), String> {
        let path = &self.preview.path;
        if read_optional(path)? != self.expected {
            return Err("配置文件在预览后有变化，请重新预览。".into());
        }
        if self.replacement == self.expected {
            return Ok(());
        }
        let Some(bytes) = self.replacement else {
            return fs::remove_file(path)
                .map_err(|_| "无法移除客户端配置档，请检查文件权限。".into());
        };
        let write = || -> io::Result<()> {
            let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            fs::create_dir_all(parent)?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            temp.write_all(&bytes)?;
            temp.flush()?;
            if self.expected.is_none() {
                temp.persist_noclobber(path)?;
            } else {
                temp.persist(path)?;
            }
            Ok(())
        };
        write().map_err(|_| "无法写入客户端配置档，请检查路径、权限或文件冲突。".into())
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.len() <= 4 * 1024 * 1024 => fs::read(path)
            .map(Some)
            .map_err(|_| "无法读取客户端配置文件，请检查权限。".into()),
        Ok(_) => Err("客户端配置路径须为普通文件，大小不能超过 4 MiB。".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("无法读取客户端配置路径，请检查权限。".into()),
    }
}

fn quote_shell(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn managed_script(
    path: PathBuf,
    script: &str,
    fields: Vec<String>,
    remove: bool,
) -> Result<Change, String> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    const MARKER: &str = "# RelayNest managed launcher. SHA-256 ";
    let fingerprint = |body: &str| URL_SAFE_NO_PAD.encode(Sha256::digest(body.as_bytes()));
    let expected = read_optional(&path)?;
    if let Some(bytes) = &expected {
        let valid = std::str::from_utf8(bytes).ok().is_some_and(|text| {
            let Some(text) = text.strip_prefix("#!/bin/sh\n") else {
                return false;
            };
            let Some((marker, body)) = text.split_once('\n') else {
                return false;
            };
            marker
                .strip_prefix(MARKER)
                .is_some_and(|digest| digest == fingerprint(body))
        });
        if !valid {
            return Err("接入脚本已存在或已被修改，请先备份并移动原文件。".into());
        }
    } else if remove {
        return Err("续流尚未安装此客户端的接入脚本。".into());
    }
    let body = script
        .strip_prefix("#!/bin/sh\n")
        .ok_or_else(|| "接入脚本格式无效。".to_string())?;
    let replacement =
        (!remove).then(|| format!("#!/bin/sh\n{MARKER}{}\n{body}", fingerprint(body)).into_bytes());
    let fields = if remove {
        vec!["移除续流生成的接入脚本".into()]
    } else {
        fields
    };
    Ok(Change {
        preview: Preview {
            path,
            fields,
            remove,
        },
        expected,
        replacement,
    })
}
