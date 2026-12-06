// The app identity switch is `app-identity.json` (docs/app-identity.md). The
// Rust code reads the shipped identity from these compile-time variables and
// never spells an identifier; the build refuses a tauri.conf.json that
// disagrees with the switch (`node scripts/set-app-identity.mjs <ship>`
// rewrites every derived place).
fn main() {
    generate_command_names();
    generate_file_preferences();
    println!("cargo:rerun-if-changed=app-identity.json");
    let read = |file: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(file).expect(file)).expect(file)
    };
    let switch = read("app-identity.json");
    let ship = switch["ship"].as_str().expect("app-identity.json: ship");
    let shipped = &switch["identities"][ship];
    let release = &switch["identities"]["release"];
    let conf = read("tauri.conf.json");
    let icon_directory = shipped["iconDirectory"].as_str().expect("iconDirectory");
    let expected_icons: Vec<String> = [
        "32x32.png",
        "128x128.png",
        "128x128@2x.png",
        "icon.icns",
        "icon.ico",
    ]
    .iter()
    .map(|name| format!("{icon_directory}/{name}"))
    .collect();
    assert_eq!(
        conf["bundle"]["icon"],
        serde_json::json!(expected_icons),
        "bundle icons disagree with the identity switch"
    );
    println!("cargo:rustc-env=TINE_ICON_DIRECTORY={icon_directory}");
    let android = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android");
    if android {
        // Google Play requires 16 KB page-size support for apps targeting
        // Android 15+. NDK 26.3 (pinned for F-Droid reproducibility) links with
        // 4 KB LOAD alignment by default. The flag lives here, not in RUSTFLAGS,
        // so F-Droid's rebuild from source gets the same layout; release.yml
        // verifies the alignment of the shipped library.
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
    }
    let android_namespace = if android {
        println!("cargo:rerun-if-changed=gen/android/app/build.gradle.kts");
        let gradle =
            std::fs::read_to_string("gen/android/app/build.gradle.kts").expect("Android Gradle");
        let field = |key: &str| {
            gradle
                .lines()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix(&format!("{key} = \""))
                        .and_then(|v| v.strip_suffix('"'))
                })
                .expect(key)
                .to_owned()
        };
        assert_eq!(
            field("applicationId"),
            shipped["androidApplicationId"]
                .as_str()
                .expect("androidApplicationId"),
            "Android applicationId disagrees with the identity switch"
        );
        Some(serde_json::Value::String(field("namespace")))
    } else {
        None
    };
    for key in ["identifier", "productName"] {
        let expected = if key == "identifier" && android_namespace.as_ref() == Some(&conf[key]) {
            // Direct cargo checks keep the canonical desktop config. The
            // Android CLI instead selects the generated Kotlin source namespace.
            android_namespace.as_ref().expect("Android namespace")
        } else {
            &shipped[key]
        };
        assert_eq!(
            &conf[key], expected,
            "tauri.conf.json `{key}` disagrees with app-identity.json (ship = {ship}); \
             run `node scripts/set-app-identity.mjs {ship}`"
        );
    }
    let text = |value: &serde_json::Value, key: &str| value[key].as_str().expect(key).to_owned();
    println!(
        "cargo:rustc-env=TINE_APP_IDENTIFIER={}",
        text(shipped, "identifier")
    );
    // The WebProcess loads this small module separately from the UI binary.
    // Reuse rustc, with no new crate or system build dependency.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let referer = format!(
            "https://{}/",
            text(shipped, "identifier").to_ascii_lowercase()
        );
        println!("cargo:rustc-env=TINE_YOUTUBE_REFERER={referer}");
        println!("cargo:rerun-if-changed=src/youtube_web_extension.rs");
        let mut compiler = std::process::Command::new(std::env::var_os("RUSTC").expect("RUSTC"));
        // Cargo selects this linker for Linux cross builds too.
        if let Some(linker) = std::env::var_os("RUSTC_LINKER") {
            compiler
                .arg("-C")
                .arg(format!("linker={}", linker.to_string_lossy()));
        }
        let status = compiler
            .args([
                "src/youtube_web_extension.rs",
                "--crate-type=cdylib",
                "--edition=2021",
                "-Copt-level=s",
                "-Cpanic=abort",
                "-Cstrip=symbols",
                "--target",
            ])
            .arg(std::env::var_os("TARGET").expect("TARGET"))
            .arg("-o")
            .arg(
                std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"))
                    .join("libtine_youtube.so"),
            )
            .env("TINE_YOUTUBE_REFERER", referer)
            .status()
            .expect("compile YouTube WebProcess extension");
        assert!(
            status.success(),
            "YouTube WebProcess extension compilation failed"
        );
    }
    println!(
        "cargo:rustc-env=TINE_PRODUCT_NAME={}",
        text(shipped, "productName")
    );
    println!(
        "cargo:rustc-env=TINE_RELEASE_IDENTIFIER={}",
        text(release, "identifier")
    );
    // `safe-back` is an INLINED plugin (src/android_safe_back.rs): it lives in
    // this crate, so nothing generates an ACL manifest for it unless this build
    // script does. Without one, `plugin:safe-back|registerListener` is refused
    // before it reaches Android, the frontend's Back listener never registers,
    // and the native owner consumes every gesture with nowhere to send it —
    // invisible from Rust and from the emulator alike (master 61a663291 line).
    // `native-integrations` (src/native_integrations.rs) is inlined the same
    // way; its frontend listens for `inboxChanged` and asks `showKeyboard`
    // after a route focuses an input (src/nativeTineLinks.ts).
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .plugin(
                "safe-back",
                tauri_build::InlinedPlugin::new()
                    .commands(&["registerListener", "removeListener"])
                    .default_permission(tauri_build::DefaultPermissionRule::AllowAllCommands),
            )
            .plugin(
                "native-integrations",
                tauri_build::InlinedPlugin::new()
                    .commands(&["registerListener", "removeListener", "showKeyboard"])
                    .default_permission(tauri_build::DefaultPermissionRule::AllowAllCommands),
            ),
    )
    .expect("failed to run tauri-build");
}

/// Generate native preference descriptors from the window's settings table.
fn generate_file_preferences() {
    const SOURCE: &str = "../src/prefs/settingsFile.json";
    println!("cargo:rerun-if-changed={SOURCE}");
    let entries: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(SOURCE).expect(SOURCE)).expect(SOURCE);
    let mut generated =
        String::from("#[allow(dead_code)]\npub(crate) mod file_prefs {\nuse super::FilePref;\n");
    for (key, value) in entries {
        let name = key.to_ascii_uppercase().replace(['-', '.'], "_");
        let declaration = if let serde_json::Value::Array(parts) = &value {
            let [prefix, suffix, _] = parts.as_slice() else {
                panic!("invalid settings-file family for {key}");
            };
            format!("(&str, &str) = ({prefix}, {suffix})")
        } else {
            let kind = match value {
                serde_json::Value::String(_) => "&str",
                serde_json::Value::Bool(_) => "bool",
                serde_json::Value::Number(ref number) if number.is_u64() => "usize",
                _ => panic!("invalid settings-file default for {key}"),
            };
            format!("FilePref<{kind}> = FilePref {{ key: {key:?}, default: {value} }}")
        };
        generated.push_str(&format!("pub(crate) const {name}: {declaration};\n"));
    }
    generated.push_str("}\n");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"));
    std::fs::write(out.join("file_preferences.rs"), generated).expect("generated file preferences");
}

/// Diagnostics accepts registered names, never arbitrary IPC text. Derive
/// every target's names from the same handler list Tauri compiles.
fn generate_command_names() {
    println!("cargo:rerun-if-changed=src/lib.rs");
    let source = std::fs::read_to_string("src/lib.rs").expect("command source");
    let marker = "generate_handler![";
    let start = source.find(marker).expect("handler list") + marker.len();
    let mut depth = 1usize;
    let end = source[start..]
        .bytes()
        .position(|byte| {
            match byte {
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            depth == 0
        })
        .expect("handler list end")
        + start;
    let names: std::collections::BTreeSet<_> = source[start..end]
        .lines()
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| !line.is_empty() && !line.starts_with("//") && !line.starts_with("#["))
        .map(|line| line.rsplit("::").next().expect("command name").trim())
        .collect();
    let generated = format!(
        "pub(crate) const KNOWN_COMMANDS: &[&str] = &{:?};\n",
        names.into_iter().collect::<Vec<_>>()
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"));
    std::fs::write(out.join("command_names.rs"), generated).expect("generated command names");
}
