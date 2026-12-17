fn main() {
    println!("cargo:rustc-check-cfg=cfg(local_session)");
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        let source = "dev/components/session.rs";
        println!("cargo:rerun-if-changed={source}");
        if std::path::Path::new(source).is_file() {
            println!("cargo:rustc-cfg=local_session");
        }
    }
    println!("cargo:rerun-if-env-changed=PROSPERO_UPDATER_PAYLOAD");
    println!("cargo:rerun-if-env-changed=PROSPERO_GITHUB_REPO");
    let out=std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let payload=out.join("updater_payload.exe");
    if let Ok(source)=std::env::var("PROSPERO_UPDATER_PAYLOAD") {
        std::fs::copy(source,&payload).expect("copy updater payload");
    } else {std::fs::write(&payload,[]).expect("empty updater payload");}
    embed_resource::compile("src/prospero.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("Windows resources");
    let mut sounds=std::fs::read_dir("sounds").expect("sounds folder").flatten()
        .filter_map(|entry|{
            let path=entry.path();
            let name=path.file_name()?.to_str()?.to_string();
            let extension=path.extension()?.to_str()?.to_ascii_lowercase();
            if !matches!(extension.as_str(),"wav"|"mp3"|"ogg")||!path.is_file(){return None}
            Some((name,path))
        }).collect::<Vec<_>>();
    sounds.sort_by(|a,b|a.0.cmp(&b.0));
    let mut source=String::from("const EMBEDDED_SOUNDS:&[(&str,&[u8])]=&[\n");
    for (name,path) in sounds {
        let path=std::fs::canonicalize(path).expect("sound path");
        source.push_str(&format!("({name:?},include_bytes!({:?})),\n",path.to_string_lossy()));
    }
    source.push_str("];\n");
    std::fs::write(out.join("embedded_sounds.rs"),source).expect("embedded sounds");
    println!("cargo:rerun-if-changed=sounds");
}
