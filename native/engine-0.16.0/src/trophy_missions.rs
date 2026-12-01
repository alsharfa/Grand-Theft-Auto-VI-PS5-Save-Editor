//! Named records from ScriptGameCompletion. A mission record is local evidence;
//! it does not certify a chapter boundary, an award or an ending.
use super::{Field, Jsav};
use serde_json::Value;
use std::collections::HashSet;

const BLOCK: u32 = 0x5299e475;
const STORY: u64 = 1;
const SIDE: u64 = 2;
const BOTH: u64 = 3;

struct Objective {
    trophy: u8,
    names: &'static str,
    kind: u64,
    // Each group contains game-labeled IDs for one title. Some titles use separate
    // identifiers for statistics and completion, so absence is inconclusive.
    // Two separate arrays require two separately named missions.
    missions: &'static [&'static [u32]],
}

const OBJECTIVES: &[Objective] = &[
    Objective {
        trophy: 1,
        names: "Gone Fishing",
        kind: STORY,
        missions: &[&[0x03da4607]],
    },
    Objective {
        trophy: 2,
        names: "What's in the Bag?",
        kind: STORY,
        missions: &[&[0x3c9b93b4]],
    },
    Objective {
        trophy: 3,
        names: "Welcome to Vice City",
        kind: STORY,
        missions: &[&[0x44457a80]],
    },
    Objective {
        trophy: 4,
        names: "Ocean Beach and Another Life",
        kind: STORY,
        missions: &[&[0x2625203a], &[0x0044803f]],
    },
    Objective {
        trophy: 5,
        names: "Starting From Zero",
        kind: STORY,
        missions: &[&[0x34a82283]],
    },
    Objective {
        trophy: 6,
        names: "The End of the Road",
        kind: STORY,
        missions: &[&[0x9530ab91, 0x96f9a142, 0x9fd04b65, 0x070c0c9b, 0x2ce5451c]],
    },
    Objective {
        trophy: 7,
        names: "Breakfast Run",
        kind: STORY,
        missions: &[&[0x9b42c930]],
    },
    Objective {
        trophy: 8,
        names: "The Cartel Heist",
        kind: STORY,
        missions: &[&[0xe9816d77]],
    },
    Objective {
        trophy: 9,
        names: "Child's Play",
        kind: STORY,
        missions: &[&[0x766ee092]],
    },
    Objective {
        trophy: 10,
        names: "Headliners",
        kind: STORY,
        missions: &[&[0x125aa80e]],
    },
    Objective {
        trophy: 11,
        names: "VCIA Takedown",
        kind: STORY,
        missions: &[&[0x360a9f27, 0x37108ffc]],
    },
    Objective {
        trophy: 12,
        names: "Operation Savage Glory",
        kind: STORY,
        missions: &[&[0x3e56d9e3, 0x050f6e37]],
    },
    Objective {
        trophy: 21,
        names: "Puff Puff Pass",
        kind: SIDE,
        missions: &[&[0xb16a68e5]],
    },
    Objective {
        trophy: 22,
        names: "Maritime Disputes",
        kind: SIDE,
        missions: &[&[0x8acced29]],
    },
    Objective {
        trophy: 23,
        names: "Hometown Heroes",
        kind: SIDE,
        missions: &[&[0x5efd1f79]],
    },
    Objective {
        trophy: 25,
        names: "Delivery Day",
        kind: SIDE,
        missions: &[&[0x69804b7d]],
    },
    Objective {
        trophy: 26,
        names: "Spin on This",
        kind: SIDE,
        missions: &[&[0x11609837]],
    },
];

fn mission_id(value: &Value) -> Option<u32> {
    if let Some(number) = value.as_i64() {
        return u32::try_from(number)
            .ok()
            .or_else(|| i32::try_from(number).ok().map(|n| n as u32));
    }
    let hex = value.get("$data")?.as_str()?.strip_prefix("0x")?;
    if hex.len() != 8 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn read_fields(block: &[u8]) -> Result<Vec<Field>, String> {
    let root: Value = serde_json::from_slice(block).map_err(|_| "Invalid mission record block.")?;
    let records = root
        .pointer("/$0x24d043f2/$0x5299e475/$0x45a134ec/$0x7ed0c5af")
        .and_then(Value::as_array)
        .ok_or("Unrecognized mission record table.")?;
    let mut story = HashSet::new();
    let mut side = HashSet::new();
    for row in records {
        let id = row
            .get("$0xea0ddfb4")
            .and_then(mission_id)
            .ok_or("Invalid mission content identifier.")?;
        let kind = row
            .get("$0x56a4ee91")
            .and_then(Value::as_u64)
            .ok_or("Invalid mission completion type.")?;
        if matches!(kind, STORY | BOTH) {
            story.insert(id);
        }
        if matches!(kind, SIDE | BOTH) {
            side.insert(id);
        }
    }
    Ok(OBJECTIVES.iter().map(|objective| {
        let completed = if objective.kind == STORY { &story } else { &side };
        let count = objective.missions.iter().filter(|group| group.iter().any(|id| completed.contains(id))).count();
        Field::info(
            format!("trophy-mission-{:02}", objective.trophy),
            format!("Mission record · {}", objective.names),
            format!("{count} of {} named mission objectives matched in this slot's completion table. The game may record stages under other IDs. A missing match leaves the outcome unknown.", objective.missions.len()),
            count.to_string(),
        )
    }).collect())
}

pub(super) fn fields(save: &Jsav<'_>) -> Result<Vec<Field>, String> {
    read_fields(save.block(BLOCK)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn filter_by_completion_type_and_count_mission_names_once() {
        let data = json!({"$0x24d043f2":{"$0x5299e475":{"$0x45a134ec":{"$0x7ed0c5af":[
            {"$0xea0ddfb4":{"$data":"0x03da4607"},"$0x56a4ee91":2},
            {"$0xea0ddfb4":0x2625203au32,"$0x56a4ee91":1},
            {"$0xea0ddfb4":{"$data":"0x0044803f"},"$0x56a4ee91":3},
            {"$0xea0ddfb4":0x9530ab91u32 as i32,"$0x56a4ee91":1},
            {"$0xea0ddfb4":{"$data":"0x96f9a142"},"$0x56a4ee91":1},
            {"$0xea0ddfb4":{"$data":"0x5efd1f79"},"$0x56a4ee91":3}
        ]}}}});
        let fields = read_fields(&serde_json::to_vec(&data).unwrap()).unwrap();
        let get = |key: &str| fields.iter().find(|f| f.key == key).unwrap().value.as_str();
        assert_eq!(get("trophy-mission-01"), "0");
        assert_eq!(get("trophy-mission-04"), "2");
        assert_eq!(get("trophy-mission-06"), "1");
        assert_eq!(get("trophy-mission-23"), "1");
        assert!(read_fields(b"{}").is_err());
    }
}
