use focus_repair::{apply, inspect, Character};
use std::{env, fs, io::Write, path::Path, process::ExitCode};

fn character(s: &str) -> Result<Character, String> {
    match s {
        "jason" => Ok(Character::Jason),
        "lucia" => Ok(Character::Lucia),
        _ => Err("Choose jason or lucia.".into()),
    }
}
fn read(path: &str) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err("Choose a decoded story file up to 64 MiB.".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}
fn save_new(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    if let Err(e) = f.write_all(data).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = fs::remove_file(path);
        return Err(e.to_string());
    }
    Ok(())
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    match &args[1..]{
        [op, path, who] if op=="inspect" => {
            let s=inspect(&read(path)?,character(who)?)?;
            println!("{{\"phone_level\":{},\"physique_tier\":{},\"current_level\":{},\"level_ups\":{},\"level_downs\":{},\"progress\":{},\"consistent\":{}}}",
                s.phone_level(),s.physique_tier,s.current_level,s.level_ups,s.level_downs,s.progress,s.consistent());Ok(())
        }
        [op,path,output,who,level] if op=="apply"=>{
            let c=character(who)?;let n=level.parse::<u8>().map_err(|_|"Choose a level from 1 to 4.")?;
            let data=apply(&read(path)?, c,n)?;save_new(Path::new(output),&data)
        }
        _=>Err("Usage: focus-repair inspect INPUT jason|lucia   OR   focus-repair apply INPUT NEW_OUTPUT jason|lucia 1..4".into())
    }
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
