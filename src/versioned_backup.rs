use std::{fs,path::{Path,PathBuf}};
use sha2::{Digest,Sha256};

fn canonical_version(value:&str)->Option<String>{
    let mut parts=value.trim_start_matches(['v','V']).split('.').map(str::parse::<u64>);
    let major=parts.next()?.ok()?;let minor=parts.next()?.ok()?;let patch=parts.next()?.ok()?;
    parts.next().is_none().then(||format!("v{major}.{minor}.{patch}"))
}

fn supports_self_update(value:&str)->bool{
    let mut parts=value.trim_start_matches(['v','V']).split('.').map(str::parse::<u64>);
    let Some(Ok(major))=parts.next() else{return false};
    let Some(Ok(minor))=parts.next() else{return false};
    let Some(Ok(patch))=parts.next() else{return false};
    parts.next().is_none()&&[major,minor,patch]>=[0,4,2]
}

fn digest(path:&Path)->Result<String,String>{
    let bytes=fs::read(path).map_err(|error|format!("Read {}: {error}",path.display()))?;
    Ok(format!("{:x}",Sha256::digest(bytes)))
}

/// Save the executable and the updater needed to run it without changing the installed copy.
pub fn preserve(exe:&Path,version:Option<&str>)->Result<PathBuf,String>{
    let folder=exe.parent().ok_or("Missing Prospero folder")?.join("backups").join(version.and_then(canonical_version).unwrap_or_else(||"legacy".into()));
    fs::create_dir_all(&folder).map_err(|error|format!("Create versioned backup: {error}"))?;
    let saved=folder.join("Prospero.exe");
    if !saved.exists(){
        let pending=folder.join("Prospero.exe.pending");
        fs::copy(exe,&pending).map_err(|error|format!("Copy original Prospero for backup: {error}"))?;
        if digest(exe)?!=digest(&pending)?{let _=fs::remove_file(&pending);return Err("Original Prospero backup did not verify".into())}
        fs::rename(&pending,&saved).map_err(|error|format!("Finish versioned backup: {error}"))?;
    }
    let companions=if version.is_some_and(supports_self_update){&["updater.exe","updater.json",".prospero-installed"][..]}else{&[".prospero-installed"][..]};
    for name in companions{
        let source=exe.with_file_name(name);
        let target=folder.join(name);
        if source.is_file()&&!target.exists(){fs::copy(&source,&target).map_err(|error|format!("Back up {name}: {error}"))?;}
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_the_original_executable_and_updater(){
        let root=std::env::temp_dir().join(format!("prospero-backup-test-{}",std::process::id()));
        let _=fs::remove_dir_all(&root);fs::create_dir_all(&root).unwrap();
        let exe=root.join("Prospero.exe");fs::write(&exe,b"original").unwrap();
        fs::write(root.join("updater.exe"),b"updater").unwrap();
        fs::write(root.join("updater.json"),b"config").unwrap();
        let backup=preserve(&exe,Some("0.4.2")).unwrap();
        assert_eq!(backup,root.join("backups/v0.4.2/Prospero.exe"));
        assert_eq!(fs::read(&backup).unwrap(),b"original");
        assert_eq!(fs::read(backup.with_file_name("updater.exe")).unwrap(),b"updater");
        assert_eq!(fs::read(&exe).unwrap(),b"original");
        let legacy=preserve(&exe,None).unwrap();
        assert_eq!(legacy,root.join("backups/legacy/Prospero.exe"));
        assert_eq!(fs::read(legacy).unwrap(),b"original");
        assert!(!root.join("backups/legacy/updater.exe").exists());
        let _=fs::remove_dir_all(root);
    }
}
