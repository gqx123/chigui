//! Calling the local `sculta` CLI and parsing its 2D section DXF output.

use chigui_core::geom::Pt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Locate the sculta executable: explicit override → SCULTA_BIN env → PATH.
pub fn find_sculta(explicit: Option<&str>) -> Option<String> {
    if let Some(e) = explicit {
        if !e.trim().is_empty() {
            return Some(e.trim().to_string());
        }
    }
    if let Ok(e) = std::env::var("SCULTA_BIN") {
        if !e.trim().is_empty() {
            return Some(e.trim().to_string());
        }
    }
    let cand = if cfg!(windows) { "sculta.exe" } else { "sculta" };
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let p = dir.join(cand);
        if p.is_file() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

fn run(bin: &str, args: &[String]) -> Result<(), String> {
    let out = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("failed to launch '{bin}': {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let msg = if err.trim().is_empty() { stdout.trim().to_string() } else { err.trim().to_string() };
        return Err(format!("sculta {} failed: {}", args.first().cloned().unwrap_or_default(), msg));
    }
    Ok(())
}

fn file_name_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// Produce a GLB for the given input using sculta if needed. Returns path to a .glb file.
pub fn ensure_glb(input: &Path, workdir: &Path, sculta_bin: Option<&str>) -> Result<PathBuf, String> {
    let ext = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "sculta" {
        let bin = find_sculta(sculta_bin)
            .ok_or_else(|| "sculta executable not found: add it to PATH or set SCULTA_BIN".to_string())?;
        let out = workdir.join("scene.glb");
        run(
            &bin,
            &[
                "eval".into(),
                "--scene".into(),
                "--out".into(),
                file_name_str(&out),
                file_name_str(input),
            ],
        )?;
        if !out.is_file() {
            return Err(format!("sculta did not produce {}", out.display()));
        }
        Ok(out)
    } else {
        // Any other format supported by sculta: convert to GLB first.
        let bin = find_sculta(sculta_bin)
            .ok_or_else(|| "sculta executable not found: add it to PATH or set SCULTA_BIN".to_string())?;
        let out = workdir.join("scene.glb");
        run(
            &bin,
            &[
                "convert".into(),
                file_name_str(input),
                "-o".into(),
                file_name_str(&out),
            ],
        )?;
        if !out.is_file() {
            return Err(format!("sculta did not produce {}", out.display()));
        }
        Ok(out)
    }
}

/// Slice the input at Z=`z` using sculta and parse the returned LWPOLYLINE loops.
pub fn section_loops_via_sculta(
    input: &Path,
    z: f64,
    workdir: &Path,
    sculta_bin: Option<&str>,
) -> Result<Vec<Vec<Pt>>, String> {
    let bin = find_sculta(sculta_bin)
        .ok_or_else(|| "sculta executable not found: add it to PATH or set SCULTA_BIN".to_string())?;
    let out = workdir.join(format!("section_{}.dxf", z.to_string().replace('.', "_").replace('-', "m")));
    run(
        &bin,
        &[
            "convert".into(),
            file_name_str(input),
            "-o".into(),
            file_name_str(&out),
            "--section".into(),
            format!("{z}"),
            "--to-unit".into(),
            "mm".into(),
        ],
    )?;
    let text = std::fs::read_to_string(&out).map_err(|e| format!("read {}: {e}", out.display()))?;
    let loops = parse_section_dxf(&text);
    if loops.is_empty() {
        return Err(format!("sculta returned no section loops at z={z}"));
    }
    Ok(loops)
}

/// Parse `LWPOLYLINE` loops from the minimal DXF produced by `sculta convert --section`.
pub fn parse_section_dxf(text: &str) -> Vec<Vec<Pt>> {
    let mut loops: Vec<Vec<Pt>> = Vec::new();
    let mut lines = text.lines();
    let mut cur: Option<Vec<Pt>> = None;
    let mut pending_x: Option<f64> = None;
    let mut last_code: Option<i32> = None;
    while let Some(code_line) = lines.next() {
        let code: i32 = match code_line.trim().parse() {
            Ok(c) => c,
            Err(_) => continue,
        };
        let Some(val_line) = lines.next() else { break };
        let val = val_line.trim();
        if code == 0 {
            if let Some(lp) = cur.take() {
                if lp.len() >= 3 {
                    loops.push(lp);
                }
            }
            if val.eq_ignore_ascii_case("LWPOLYLINE") {
                cur = Some(Vec::new());
            }
            pending_x = None;
            last_code = Some(code);
            continue;
        }
        if let Some(lp) = cur.as_mut() {
            if code == 10 {
                if let Ok(v) = val.parse::<f64>() {
                    pending_x = Some(v);
                }
            } else if code == 20 {
                if let (Some(x), Ok(y)) = (pending_x.take(), val.parse::<f64>()) {
                    lp.push(Pt::new(x, y));
                }
            }
        }
        last_code = Some(code);
    }
    if let Some(lp) = cur.take() {
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    let _ = last_code;
    loops
}

/// Unique temporary working directory for one projection job.
pub struct WorkDir {
    pub path: PathBuf,
}

impl WorkDir {
    pub fn new() -> Result<WorkDir, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("chigui_{}_{}", std::process::id(), nanos));
        std::fs::create_dir_all(&p).map_err(|e| format!("create temp dir {}: {e}", p.display()))?;
        Ok(WorkDir { path: p })
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}