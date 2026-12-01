use gta_bank::archive;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn read_plan(path: &OsString) -> Result<Vec<gta_bank::content::Change>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn reference(argument: &OsString) -> Option<&Path> {
    if argument == "-" { None } else { Some(Path::new(argument)) }
}

fn paths(arguments: &[OsString]) -> Vec<PathBuf> {
    arguments.iter().map(PathBuf::from).collect()
}

fn run(args: &[OsString]) -> Result<archive::Report, String> {
    match args {
        [action, ref_arg, files @ ..] if action == "open-saves" && !files.is_empty() => {
            archive::inspect_loose(&paths(files), reference(ref_arg))
        }
        [action, ref_arg, dir] if action == "open-folder" => {
            archive::LooseSource::Folder(PathBuf::from(dir)).inspect(reference(ref_arg))
        }
        [action, ref_arg, dir, out, plan] if action == "apply-folder" => {
            archive::LooseSource::Folder(PathBuf::from(dir)).export_changes(reference(ref_arg), Path::new(out), &read_plan(plan)?, None)
        }
        [action, ref_arg, dir, out, id] if action == "slot-folder" => {
            archive::LooseSource::Folder(PathBuf::from(dir)).export_slot(reference(ref_arg), Path::new(out), id.to_str().ok_or("Invalid slot name.")?, None)
        }
        [action, ref_arg, out, plan, files @ ..] if action == "apply-saves" && !files.is_empty() => {
            archive::export_loose_changes(&paths(files), reference(ref_arg), Path::new(out), &read_plan(plan)?, None)
        }
        [action, ref_arg, out, id, files @ ..] if action == "slot-saves" && !files.is_empty() => {
            let id = id.to_str().ok_or("Invalid slot name.")?;
            archive::export_loose_slot(&paths(files), reference(ref_arg), Path::new(out), id, None)
        }
        [action, input] if action == "inspect" => archive::inspect(Path::new(input)),
        [action, packed, decoded] if action == "pair" => {
            archive::inspect_paired(Path::new(packed), Path::new(decoded))
        }
        [action, input, output, id] if action == "slot-zip" => {
            let id = id.to_str().ok_or("Invalid slot name.")?;
            archive::export_slot(Path::new(input), Path::new(output), id, None)
        }
        [action, packed, decoded, output, id] if action == "slot-zip-paired" => {
            let id = id.to_str().ok_or("Invalid slot name.")?;
            archive::export_paired_slot(
                Path::new(packed),
                Path::new(decoded),
                Path::new(output),
                id,
                None,
                None,
            )
        }
        [action, input, output, plan] if action == "apply" => {
            archive::export_changes(Path::new(input), Path::new(output), &read_plan(plan)?, None)
        }
        [action, packed, decoded, output, plan] if action == "apply-paired" => {
            archive::export_paired_changes(
                Path::new(packed),
                Path::new(decoded),
                Path::new(output),
                &read_plan(plan)?,
                None,
                None,
            )
        }
        [action, input, output, scope, amount] if action == "export" => {
            let scope = scope.to_str().ok_or("Invalid slot selection.")?;
            let digits = amount.to_str().ok_or("Invalid bank amount.")?;
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Enter the bank balance in whole dollars using digits only.".to_string());
            }
            let amount = digits.parse::<u64>().map_err(|_| "The bank amount is too large.")?;
            archive::export(Path::new(input), Path::new(output), scope, amount)
        }
        _ => Err("Usage:\n  gta-bank-cli profile Player|SettingsProfileSettings\n  gta-bank-cli open-saves REFERENCE_OR_DASH INPUT...\n  gta-bank-cli open-folder REFERENCE_OR_DASH FOLDER\n  gta-bank-cli apply-folder REFERENCE_OR_DASH FOLDER NEW_OUTPUT PLAN.json\n  gta-bank-cli slot-folder REFERENCE_OR_DASH FOLDER NEW_SLOT_ZIP manual|autosave\n  gta-bank-cli export-folder DECODED_WORKSPACE_ZIP DESTINATION_FOLDER\n  gta-bank-cli apply-saves REFERENCE_OR_DASH NEW_OUTPUT PLAN.json INPUT...\n  gta-bank-cli slot-saves REFERENCE_OR_DASH NEW_SLOT_ZIP manual|autosave INPUT...\n  gta-bank-cli inspect INPUT\n  gta-bank-cli pair PACKED_ZIP ORIGINAL_DECODED_ZIP\n  gta-bank-cli export INPUT NEW_OUTPUT manual|autosave|both|raw WHOLE_DOLLARS\n  gta-bank-cli apply INPUT NEW_OUTPUT PLAN.json\n  gta-bank-cli apply-paired PACKED_ZIP ORIGINAL_DECODED_ZIP NEW_OUTPUT PLAN.json\n  gta-bank-cli slot-zip INPUT_ZIP NEW_SLOT_ZIP manual|autosave\n  gta-bank-cli slot-zip-paired PACKED_ZIP ORIGINAL_DECODED_ZIP NEW_SLOT_ZIP manual|autosave".into()),
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [action, input] = args.as_slice() {
        if action == "profile" {
            match gta_bank::profiles::inspect(Path::new(input)) {
                Ok(profile) => { println!("{}", serde_json::to_string_pretty(&profile).unwrap()); }
                Err(error) => { eprintln!("{error}"); std::process::exit(1); }
            }
            return;
        }
    }
    if let [action, workspace, directory] = args.as_slice() {
        if action == "export-folder" {
            match gta_bank::fileset::export_loose_directory(Path::new(workspace), Path::new(directory), None) {
                Ok(folder) => println!("{}", folder.display()),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            }
            return;
        }
    }
    match run(&args) {
        Ok(report) => println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("serializable report")
        ),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}
