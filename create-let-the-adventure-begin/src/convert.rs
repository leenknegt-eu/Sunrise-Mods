//! The jar's 1.21.1-era JSON and command text, brought to the shapes 26.3 reads.
//!
//! Each function takes a file's bytes and returns the converted bytes, or `None` when
//! the file already loads as it is. They are pure and idempotent: a file already in
//! 26.3's shape converts to itself, so the converters can run over whatever version of a
//! file wins the pack stack (a world's data pack may override the jar's).

use mod_api::serde_json::{Value, from_slice, json, to_vec};

/// A predicate file (`LootItemCondition.DIRECT_CODEC`): 26.3 dispatches on `type`, and a
/// predicate's root is one condition, so a root list becomes an `all_of`.
pub fn predicate(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: Value = from_slice(bytes).ok()?;
    let converted = match &value {
        Value::Array(_) => all_of(&value),
        other => condition(other),
    };
    changed(value, converted)
}

/// A loot table: the same `condition` to `type` rename everywhere, plus the two
/// conditional forms 26.3 replaced with singular fields.
pub fn loot_table(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: Value = from_slice(bytes).ok()?;
    let mut converted = condition(&value);
    entry_conditions(&mut converted);
    function_conditions(&mut converted);
    changed(value, converted)
}

/// A processor list or template pool: block states written in the old NBT-style
/// `{"Name": ..., "Properties": ...}` shape become 26.3's `{"id": ..., "properties": ...}`.
pub fn block_states(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: Value = from_slice(bytes).ok()?;
    let mut converted = value.clone();
    rename_block_states(&mut converted);
    changed(value, converted)
}

/// A function file (`.mcfunction`): gamerules are registry ids in 26.3, so the old
/// camelCase names are rewritten to the ids the game's own save upgrader uses, and
/// `/summon` NBT is brought to the entity shapes 26.3 reads ([`entity_nbt`]).
///
/// Not delivered yet: `data_pack_files` writes every contributed file as `.json`, so
/// the game cannot receive a converted `.mcfunction` (`jar_data::Kind::Function`).
/// The four upstream functions with old gamerule names therefore stay unloaded.
pub fn function(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut converted = String::with_capacity(text.len());
    let mut renamed = 0;
    for line in text.split_inclusive('\n') {
        let mut line = line.to_owned();
        for (old, new) in GAMERULES {
            let command = format!("gamerule {old}");
            if line.contains(&command) {
                line = line.replace(&command, &format!("gamerule {new}"));
                renamed += 1;
            }
        }
        let upgraded = entity_nbt(&line);
        if upgraded != line {
            line = upgraded;
            renamed += 1;
        }
        converted.push_str(&line);
    }
    (renamed > 0).then(|| converted.into_bytes())
}

/// 1.21.1 entity NBT in a command, as 26.3 reads it: attribute ids lost their
/// `generic.`/`horse.`/`player.`/`zombie.` prefixes (`AttributesRenameFix`), and
/// equipment moved from `HandItems`/`ArmorItems`/`*DropChances` to the
/// `equipment`/`drop_chances` compounds (`EquipmentFormatFix`).
fn entity_nbt(line: &str) -> String {
    if !line.contains("summon ") {
        return line.to_owned();
    }
    let mut line = line.to_owned();
    for prefix in ATTRIBUTE_PREFIXES {
        line = line.replace(&format!("id:\"{prefix}"), "id:\"");
        line = line.replace(&format!("id: \"{prefix}"), "id: \"");
    }
    let hands = take_list(&mut line, "HandItems");
    let armor = take_list(&mut line, "ArmorItems");
    let hand_chances = take_list(&mut line, "HandDropChances");
    let armor_chances = take_list(&mut line, "ArmorDropChances");
    let mut equipment = Vec::new();
    let mut chances = Vec::new();
    for (slots, items, drop) in [
        (&["mainhand", "offhand"][..], hands, hand_chances),
        (&["feet", "legs", "chest", "head"][..], armor, armor_chances),
    ] {
        let Some(items) = items else { continue };
        for (slot, stack) in slots.into_iter().zip(items.iter()) {
            if stack.trim() != "{}" && !stack.trim().is_empty() {
                equipment.push(format!("{slot}:{}", stack.trim()));
            }
        }
        for (slot, chance) in slots.into_iter().zip(drop.unwrap_or_default().iter()) {
            // The default 0.085 is left out, as the game's fix does.
            if chance.trim() != "0.085f" {
                chances.push(format!("{slot}:{}", chance.trim()));
            }
        }
    }
    let mut fields = Vec::new();
    if !equipment.is_empty() {
        fields.push(format!("equipment:{{{}}}", equipment.join(",")));
    }
    if !chances.is_empty() {
        fields.push(format!("drop_chances:{{{}}}", chances.join(",")));
    }
    if fields.is_empty() {
        return line;
    }
    // The summon command's root compound: the first `{` after `summon`.
    let Some(summon) = line.find("summon ") else {
        return line;
    };
    let Some(open) = line[summon..].find('{').map(|at| summon + at) else {
        return line;
    };
    let comma = if line[open + 1..].starts_with('}') {
        ""
    } else {
        ","
    };
    line.insert_str(open + 1, &format!("{}{comma}", fields.join(",")));
    line
}

/// The old attribute id prefixes, dropped by the game's `AttributesRenameFix`.
const ATTRIBUTE_PREFIXES: [&str; 4] = ["generic.", "horse.", "player.", "zombie."];

/// Takes the `field:[...]` list out of `line` (with one adjacent comma) and returns its
/// top-level elements. `None` when the field is absent or the brackets don't close.
fn take_list(line: &mut String, field: &str) -> Option<Vec<String>> {
    let start = line.find(&format!("{field}:["))?;
    let open = start + field.len() + 1;
    let close = matching_bracket(line.as_bytes(), open)?;
    let items = split_top_level(&line[open + 1..close]);
    let mut end = close + 1;
    let mut start = start;
    if line[end..].starts_with(',') {
        end += 1;
    } else if line[..start].ends_with(',') {
        start -= 1;
    }
    line.replace_range(start..end, "");
    Some(items)
}

/// The index of the bracket closing the one at `open`, skipping quoted strings.
fn matching_bracket(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if quoted {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => quoted = true,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return (b == b']').then_some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits a compound/list body on the commas outside brackets and strings.
fn split_top_level(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    let mut current = String::new();
    for c in text.chars() {
        if quoted {
            current.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        items.push(current);
    }
    items
}

/// A recipe: 1.21.1 ingredients name their item or tag in a one-key object
/// (`{"item": id}`, `{"tag": tag}`); 26.3 writes an id or `#tag` string.
pub fn recipe(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: Value = from_slice(bytes).ok()?;
    let mut converted = value.clone();
    ingredients(&mut converted);
    changed(value, converted)
}

/// The old gamerule command names and the registry ids that replaced them
/// (`GameRules`, as the game's save upgrader maps them). Only names that keep their
/// meaning; inverted ones (`disableElytraMovementCheck`) have no plain rename.
const GAMERULES: &[(&str, &str)] = &[
    ("commandBlockOutput", "command_block_output"),
    ("sendCommandFeedback", "send_command_feedback"),
];

fn changed(before: Value, after: Value) -> Option<Vec<u8>> {
    (before != after).then(|| to_vec(&after).ok()).flatten()
}

/// One condition, with its discriminator renamed and every nested value converted.
fn condition(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut map = map.clone();
            if !map.contains_key("type")
                && let Some(Value::String(kind)) = map.remove("condition")
            {
                map.insert("type".into(), Value::String(kind));
            }
            for nested in map.values_mut() {
                *nested = condition(nested);
            }
            Value::Object(map)
        }
        Value::Array(items) => Value::Array(items.iter().map(condition).collect()),
        other => other.clone(),
    }
}

/// A list of conditions as one: `all_of` with the converted terms.
fn all_of(value: &Value) -> Value {
    match value {
        Value::Array(items) => json!({
            "type": "minecraft:all_of",
            "terms": items.iter().map(condition).collect::<Vec<_>>(),
        }),
        other => condition(other),
    }
}

/// An entry's or pool's old `conditions` list becomes its singular `condition`,
/// joined with any condition already there.
fn entry_conditions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            // The registry check comes first: `remove` must not run for a function,
            // whose conditions are handled by `function_conditions`.
            if (map.contains_key("type") || map.contains_key("rolls"))
                && let Some(conditions) = map.remove("conditions")
            {
                let mut joined = all_of(&conditions);
                if let Some(existing) = map.remove("condition") {
                    joined = json!({
                        "type": "minecraft:all_of",
                        "terms": [condition(&existing), joined],
                    });
                }
                map.insert("condition".into(), joined);
            }
            for nested in map.values_mut() {
                entry_conditions(nested);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(entry_conditions),
        _ => {}
    }
}

/// A function's old `conditions` list: 26.3 has no per-function condition, so an
/// entry whose only conditioned function is one of several is split into
/// `alternatives`: the entry with the condition (running the function) first, the
/// entry without it second, which is exactly "run the function when it holds".
fn function_conditions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for nested in map.values_mut() {
                function_conditions(nested);
            }
            // Only an entry's `functions` list: a function's own `functions` (a
            // sequence) holds functions, not entries, and has no entry to split.
            if !map.contains_key("type") {
                return;
            }
            let Some(functions) = map.get("functions").and_then(Value::as_array) else {
                return;
            };
            // An empty list conditions nothing: drop the field, as 26.3 has no place for it.
            let mut empty = false;
            for function in functions {
                if let Some(f) = function.as_object()
                    && f.get("conditions")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                {
                    empty = true;
                }
            }
            if empty && let Some(list) = map.get_mut("functions").and_then(Value::as_array_mut) {
                for function in list {
                    if let Some(f) = function.as_object_mut()
                        && f.get("conditions")
                            .and_then(Value::as_array)
                            .is_some_and(Vec::is_empty)
                    {
                        f.remove("conditions");
                    }
                }
            }
            let Some(functions) = map.get("functions").and_then(Value::as_array) else {
                return;
            };
            let conditioned: Vec<usize> = functions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.get("conditions").is_some())
                .map(|(i, _)| i)
                .collect();
            let [index] = conditioned[..] else {
                return;
            };
            if map.contains_key("condition") {
                return;
            }
            let mut with = Value::Object(map.clone());
            let mut without = Value::Object(map.clone());
            let mut function = functions[index].clone();
            let conditions = function
                .as_object_mut()
                .and_then(|f| f.remove("conditions"))
                .unwrap_or(Value::Null);
            if let Some(list) = with
                .as_object_mut()
                .and_then(|e| e.get_mut("functions"))
                .and_then(Value::as_array_mut)
            {
                list[index] = function;
            }
            if let Some(list) = without
                .as_object_mut()
                .and_then(|e| e.get_mut("functions"))
                .and_then(Value::as_array_mut)
            {
                list.remove(index);
            }
            with.as_object_mut()
                .unwrap()
                .insert("condition".into(), all_of(&conditions));
            *value = json!({
                "type": "minecraft:alternatives",
                "children": [with, without],
            });
        }
        Value::Array(items) => items.iter_mut().for_each(function_conditions),
        _ => {}
    }
}

fn rename_block_states(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(name)) = map.remove("Name") {
                map.insert("id".into(), Value::String(name));
            }
            if let Some(properties) = map.remove("Properties") {
                map.insert("properties".into(), properties);
            }
            for nested in map.values_mut() {
                rename_block_states(nested);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(rename_block_states),
        _ => {}
    }
}

fn ingredients(value: &mut Value) {
    match value {
        Value::Object(map)
            if map.len() == 1 && (map.contains_key("item") || map.contains_key("tag")) =>
        {
            let new = match (map.get("item"), map.get("tag")) {
                (Some(Value::String(item)), _) => item.clone(),
                (_, Some(Value::String(tag))) => format!("#{tag}"),
                _ => return,
            };
            *value = Value::String(new);
        }
        Value::Object(map) => {
            for (key, nested) in map.iter_mut() {
                // Results keep their form, and a load condition's arguments are its own.
                if !matches!(key.as_str(), "result" | "results" | "neoforge:conditions") {
                    ingredients(nested);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(ingredients),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn json_of(bytes: Vec<u8>) -> Value {
        from_slice(&bytes).unwrap()
    }

    #[test]
    fn a_predicate_root_list_becomes_all_of_with_typed_conditions() {
        let old = br#"[{"condition":"minecraft:random_chance","chance":0.1}]"#;
        let new = json_of(predicate(old).unwrap());
        assert_eq!(
            new,
            json!({"type":"minecraft:all_of","terms":[
                {"type":"minecraft:random_chance","chance":0.1}]})
        );
        // A root object is converted in place.
        let old = br#"{"condition":"minecraft:random_chance","chance":0.1}"#;
        assert_eq!(
            json_of(predicate(old).unwrap()),
            json!({"type":"minecraft:random_chance","chance":0.1})
        );
        // Already 26.3: no change, so no override.
        assert_eq!(predicate(&to_vec(&new).unwrap()), None);
        assert_eq!(predicate(b"not json"), None);
    }

    #[test]
    fn nested_conditions_are_typed_in_every_shape() {
        let old = json!({
            "condition": "minecraft:all_of",
            "terms": [
                {"condition": "minecraft:inverted", "term": {"condition": "minecraft:random_chance", "chance": 0.5}},
                "minecraft:a_predicate",
            ],
            "conditions": [{"condition": "minecraft:random_chance", "chance": 1.0}],
        });
        let new = condition(&old);
        assert_eq!(new["type"], "minecraft:all_of");
        assert_eq!(new["terms"][0]["type"], "minecraft:inverted");
        assert_eq!(new["terms"][0]["term"]["type"], "minecraft:random_chance");
        assert_eq!(new["terms"][1], "minecraft:a_predicate");
        // `condition` is only the discriminator of a condition object.
        assert_eq!(new["conditions"][0]["type"], "minecraft:random_chance");
        // A condition object that already has a type keeps its fields.
        let typed = json!({"type": "minecraft:random_chance", "chance": 0.2});
        assert_eq!(condition(&typed), typed);
    }

    #[test]
    fn an_entrys_conditions_become_its_singular_condition() {
        let old = json!({"type": "minecraft:item", "name": "minecraft:map",
            "conditions": [{"condition": "minecraft:random_chance", "chance": 0.5}]});
        let mut new = condition(&old);
        entry_conditions(&mut new);
        assert!(new.get("conditions").is_none());
        assert_eq!(new["condition"]["type"], "minecraft:all_of");
        assert_eq!(
            new["condition"]["terms"][0]["type"],
            "minecraft:random_chance"
        );
        // A pool's conditions move too, joined with one already there.
        let mut pool = json!({"rolls": 1, "condition": {"type": "minecraft:random_chance", "chance": 0.2},
            "conditions": [{"type": "minecraft:random_chance", "chance": 0.5}]});
        entry_conditions(&mut pool);
        assert_eq!(pool["condition"]["type"], "minecraft:all_of");
        assert_eq!(pool["condition"]["terms"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_loot_tables_conditions_are_all_converted() {
        let old = json!({
            "type": "minecraft:chest",
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:golden_axe",
                    "functions": [{
                        "function": "minecraft:set_enchantments",
                        "enchantments": {"minecraft:unbreaking": 1},
                        "conditions": [{"condition": "minecraft:random_chance", "chance": 0.5}],
                    }],
                }],
            }],
        });
        let new = json_of(loot_table(&to_vec(&old).unwrap()).unwrap());
        let entry = &new["pools"][0]["entries"][0];
        // The function's conditions were not dropped by the entry pass: the entry
        // became alternatives, the first child carrying them as its condition.
        assert_eq!(entry["type"], "minecraft:alternatives");
        assert_eq!(
            entry["children"][0]["condition"]["type"],
            "minecraft:all_of"
        );
        assert_eq!(
            entry["children"][0]["condition"]["terms"][0]["type"],
            "minecraft:random_chance"
        );
        assert_eq!(
            entry["children"][0]["functions"][0]["function"],
            "minecraft:set_enchantments"
        );
        assert!(
            entry["children"][1]["functions"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_conditioned_function_is_split_into_alternatives() {
        let old = json!({"type": "minecraft:item", "name": "minecraft:golden_axe",
        "functions": [
            {"function": "minecraft:set_count", "count": 2},
            {"function": "minecraft:set_enchantments", "enchantments": {"minecraft:unbreaking": 1},
             "conditions": [{"condition": "minecraft:random_chance", "chance": 0.5}]},
        ]});
        let mut new = condition(&old);
        function_conditions(&mut new);
        assert_eq!(new["type"], "minecraft:alternatives");
        let children = new["children"].as_array().unwrap();
        assert_eq!(children[0]["condition"]["type"], "minecraft:all_of");
        assert_eq!(children[0]["functions"].as_array().unwrap().len(), 2);
        assert_eq!(children[1]["functions"].as_array().unwrap().len(), 1);
        assert_eq!(
            children[1]["functions"][0]["function"],
            "minecraft:set_count"
        );
        // No conditioned function: left alone.
        let plain = json!({"type": "minecraft:item", "functions": [{"function": "minecraft:set_count", "count": 1}]});
        let mut copy = plain.clone();
        function_conditions(&mut copy);
        assert_eq!(copy, plain);
        // A sequence function's children are functions, not entries: untouched.
        let sequence = json!({"type": "minecraft:item", "name": "minecraft:stone", "functions": [
            {"function": "minecraft:sequence", "functions": [
                {"function": "minecraft:set_count", "count": 1, "conditions": [{"type": "minecraft:random_chance", "chance": 0.5}]}]}]});
        let mut copy = sequence.clone();
        function_conditions(&mut copy);
        assert_eq!(
            copy["functions"][0]["conditions"],
            sequence["functions"][0]["conditions"]
        );
        assert_eq!(copy["type"], "minecraft:item");
        // An empty conditions list conditions nothing: dropped, no alternatives.
        let empty = json!({"type": "minecraft:item", "functions": [
            {"function": "minecraft:set_count", "count": 1, "conditions": []}]});
        let mut copy = empty.clone();
        function_conditions(&mut copy);
        assert_eq!(
            copy,
            json!({"type": "minecraft:item", "functions": [{"function": "minecraft:set_count", "count": 1}]})
        );
    }

    #[test]
    fn old_block_states_are_renamed() {
        let old = br#"{"processors":[{"processor_type":"minecraft:rule","rules":[{"input_predicate":{"predicate_type":"minecraft:block_match","block":"minecraft:stone"},"location_predicate":{"predicate_type":"minecraft:always_true"},"output_state":{"Name":"minecraft:packed_mud"}}]},{"processor_type":"minecraft:block_ignore","blocks":[{"Name":"minecraft:structure_block"}]}]}"#;
        let new = json_of(block_states(old).unwrap());
        assert_eq!(
            new["processors"][0]["rules"][0]["output_state"]["id"],
            "minecraft:packed_mud"
        );
        assert_eq!(
            new["processors"][1]["blocks"][0]["id"],
            "minecraft:structure_block"
        );
        // Properties travel with their state.
        let old =
            br#"{"output_state":{"Name":"minecraft:stone_slab","Properties":{"type":"top"}}}"#;
        let new = json_of(block_states(old).unwrap());
        assert_eq!(new["output_state"]["id"], "minecraft:stone_slab");
        assert_eq!(new["output_state"]["properties"]["type"], "top");
        // Already 26.3.
        assert_eq!(block_states(&to_vec(&new).unwrap()), None);
    }

    #[test]
    fn function_gamerules_are_renamed() {
        let old =
            b"gamerule sendCommandFeedback true\ntp @n ~ ~ ~\ngamerule commandBlockOutput false\n";
        let new = String::from_utf8(function(old).unwrap()).unwrap();
        assert_eq!(
            new,
            "gamerule send_command_feedback true\ntp @n ~ ~ ~\ngamerule command_block_output false\n"
        );
        assert_eq!(function(b"tp @n ~ ~ ~\n"), None);
        assert_eq!(function(&[0xff]), None);
    }

    #[test]
    fn summon_equipment_moves_to_the_new_compounds() {
        let line = "summon minecraft:zombie ~ ~ ~ {Health:20,HandItems:[{}, {id:\"minecraft:totem_of_undying\"}],ArmorItems:[{},{},{},{id:\"minecraft:iron_helmet\"}],ArmorDropChances:[0.085f,0.085f,0.085f,0f],Tags:[\"boss\"]}";
        let new = entity_nbt(line);
        assert!(new.contains("equipment:{offhand:{id:\"minecraft:totem_of_undying\"},head:{id:\"minecraft:iron_helmet\"}}"), "{new}");
        assert!(new.contains("drop_chances:{head:0f}"), "{new}");
        assert!(!new.contains("HandItems") && !new.contains("ArmorItems"));
        assert!(new.contains("Health:20"));
        assert!(new.contains("Tags:[\"boss\"]"));
        // A hand list without an armor list still converts.
        let new = entity_nbt("summon minecraft:vindicator ~ ~ ~ {HandItems:[{id:iron_axe},{}]}");
        assert_eq!(
            new,
            "summon minecraft:vindicator ~ ~ ~ {equipment:{mainhand:{id:iron_axe}}}"
        );
        // Already 26.3, or not a summon: unchanged.
        let current = "summon minecraft:zombie ~ ~ ~ {equipment:{offhand:{id:\"minecraft:totem_of_undying\"}}}";
        assert_eq!(entity_nbt(current), current);
        let other = "execute at @n[tag=evoker_evoker] run particle minecraft:flame ~ ~ ~ 0 0 0 1 1";
        assert_eq!(entity_nbt(other), other);
    }

    #[test]
    fn attribute_ids_lose_their_old_prefixes() {
        let line = "summon minecraft:evoker ~ ~1 ~ {Health:200,attributes:[{id:\"generic.max_health\",base:200f},{id: \"generic.movement_speed\",base:0.18f},{id:\"minecraft:armor\",base:2f}]}";
        let new = entity_nbt(line);
        assert!(new.contains("id:\"max_health\""), "{new}");
        assert!(new.contains("id: \"movement_speed\""), "{new}");
        assert!(new.contains("id:\"minecraft:armor\""), "{new}");
        assert!(!new.contains("generic."), "{new}");
    }

    #[test]
    fn bracket_helpers_skip_nested_and_quoted_text() {
        assert_eq!(matching_bracket(b"[a,[b],{c:1}]", 0), Some(12));
        assert_eq!(matching_bracket(b"[\"a]b\",x]", 0), Some(8));
        assert_eq!(matching_bracket(b"[unclosed", 0), None);
        assert_eq!(
            split_top_level("{a:[1,2]}, q\"x,y\", 3"),
            vec!["{a:[1,2]}", " q\"x,y\"", " 3"]
        );
    }

    #[test]
    fn old_recipe_ingredients_are_strings() {
        let old = json!({
            "type": "create:mixing",
            "ingredients": [
                {"item": "minecraft:rabbit_foot"},
                {"type": "fluid_stack", "amount": 250, "fluid": "create:potion"},
            ],
            "results": [{"type": "fluid_stack", "amount": 500, "id": "create:potion"}],
        });
        let new = json_of(recipe(&to_vec(&old).unwrap()).unwrap());
        assert_eq!(new["ingredients"][0], "minecraft:rabbit_foot");
        assert_eq!(new["ingredients"][1]["type"], "fluid_stack");
        assert_eq!(new["results"], old["results"]);
        let tag = json!({"ingredients": [{"tag": "c:ingots"}]});
        assert_eq!(
            json_of(recipe(&to_vec(&tag).unwrap()).unwrap())["ingredients"][0],
            "#c:ingots"
        );
        assert_eq!(recipe(b"[]"), None);
    }
}
