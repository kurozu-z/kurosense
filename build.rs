use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn rc_in(base: &Path) -> Option<PathBuf> {
    let host = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };
    [base.join("rc.exe"), base.join(host).join("rc.exe"),
     base.join("x64").join("rc.exe"), base.join("x86").join("rc.exe")]
        .into_iter().find(|p| p.is_file())
}

fn sdk_version(path: &Path) -> Option<Vec<u32>> {
    path.file_name()?.to_str()?.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>,_>>().ok()
}

fn resource_compiler() -> PathBuf {
    if let Some(rc) = env::var_os("RC").filter(|p| !p.is_empty()) {
        return PathBuf::from(rc);
    }
    if let Some(path) = env::var_os("PATH") {
        if let Some(rc) = env::split_paths(&path).find_map(|p| rc_in(&p)) {
            return rc;
        }
    }
    if let Some(bin) = env::var_os("WindowsSdkVerBinPath") {
        if let Some(rc) = rc_in(Path::new(&bin)) {
            return rc;
        }
    }
    let mut bins = Vec::new();
    if let Some(sdk) = env::var_os("WindowsSdkDir") {
        bins.push(PathBuf::from(sdk).join("bin"));
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(dir) = env::var_os(var) {
            bins.push(PathBuf::from(dir).join(r"Windows Kits\10\bin"));
        }
    }
    for bin in bins {
        let mut versions: Vec<_> = fs::read_dir(&bin).into_iter().flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                Some((sdk_version(&path)?, path))
            }).collect();
        versions.sort_by(|a,b| b.0.cmp(&a.0));
        for (_,version) in versions {
            if let Some(rc) = rc_in(&version) { return rc; }
        }
        if let Some(rc) = rc_in(&bin) { return rc; }
    }
    panic!("Windows SDK resource compiler rc.exe not found. Install the Windows SDK, use a Visual Studio Developer Command Prompt, or set RC to the compiler path.");
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/KuroSense.rc");
    println!("cargo:rerun-if-changed=assets/icon/KuroSense.ico");
    for var in ["RC","PATH","WindowsSdkVerBinPath","WindowsSdkDir","ProgramFiles(x86)","ProgramFiles"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    assert_eq!(env::var("CARGO_CFG_TARGET_ENV").as_deref(), Ok("msvc"),
        "KuroSense Windows builds require the MSVC toolchain");
    println!("cargo:rerun-if-changed=src/audio_wasapi.cpp");
    cc::Build::new().cpp(true).file("src/audio_wasapi.cpp").flag_if_supported("/std:c++17").flag_if_supported("/EHsc").compile("ks_wasapi");
    let icon_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/icon");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("kurosense-icon.res");
    let rc = resource_compiler();
    let result = Command::new(&rc).current_dir(icon_dir)
        .arg("/nologo").arg("/fo").arg(&output).arg("KuroSense.rc").status()
        .unwrap_or_else(|e| panic!("Failed to run Windows resource compiler {}: {e}",rc.display()));
    assert!(result.success(), "Windows resource compiler failed: {result}");
    println!("cargo:rustc-link-arg-bin=kurosense={}",output.display());
}
