//! The launcher's additions to a lab's spec: machines it adds to the lab (the attack box), kept
//! beside the lab in [`FILE`], a YAML layer merged into its `isoloom.yml` with Isoloom's own merge
//! each time the lab is read. A machine of the layer may replace one of the spec wholesale (its
//! name in the layer's `replace:` list, which only the launcher reads): the spec's machine is
//! dropped before the merge, so none of its fields carry over. Which of its machines is the
//! learner's attack box is the layer's `attack_box:` (also the launcher's only), so no other
//! machine of the layer is taken for it. The published spec is never
//! written: taking a machine out removes it from the layer, and a lab with no additions has no
//! layer at all.

use std::path::Path;

use serde_yaml_ng::{Mapping, Value};

use crate::error::{Error, Result};

/// The layer, in the lab's folder.
pub(crate) const FILE: &str = ".cyberctf-overlay.yml";

/// The layer's own key: the spec machines its machines replace wholesale.
const REPLACE: &str = "replace";

/// The layer's own key: which of its machines is the attack box.
const ATTACK_BOX: &str = "attack_box";

/// The layer's own key: its attack box is a container with a desktop.
const ATTACK_BOX_DESKTOP: &str = "attack_box_desktop";

/// The layer's own key: its attack box is a VM without a desktop.
const ATTACK_BOX_HEADLESS: &str = "attack_box_headless";

/// The layer's own keys about its attack box: never merged into the spec, gone with the box.
const BOX_MARKS: [&str; 3] = [ATTACK_BOX, ATTACK_BOX_DESKTOP, ATTACK_BOX_HEADLESS];

/// Takes the attack box's marks ([`BOX_MARKS`]) out of `layer`.
fn unmark(layer: &mut Value) {
    if let Some(m) = layer.as_mapping_mut() {
        for key in BOX_MARKS {
            m.remove(key);
        }
    }
}

/// The lab's spec text in `dir`, with the layer merged in when there is one. The outer error is
/// the layer's (it exists but can't be read: never taken for no layer, which would quietly drop
/// the launcher's machines from the lab); the inner one the spec's.
pub(super) fn spec_text(dir: &Path) -> Result<isoloom_spec::Result<String>> {
    let layer = read(dir)?;
    Ok(merged(dir, layer))
}

/// The spec in `dir` with `layer` merged in.
fn merged(dir: &Path, layer: Option<Value>) -> isoloom_spec::Result<String> {
    let path = isoloom_spec::find(dir)?;
    let text = std::fs::read_to_string(&path).map_err(|source| isoloom_spec::Error::Read { path, source })?;
    let Some(mut layer) = layer else { return Ok(text) };
    unmark(&mut layer);
    let replaced = layer.as_mapping_mut().and_then(|m| m.remove(REPLACE));
    let Some(replaced) = replaced.as_ref().and_then(Value::as_sequence).filter(|r| !r.is_empty()) else {
        return isoloom_spec::defaults::override_spec_with(&text, Some(&layer), &[]);
    };
    let mut spec: Value = serde_yaml_ng::from_str(&text)?;
    if let Some(machines) = spec.get_mut("machines").and_then(Value::as_mapping_mut) {
        for name in replaced {
            machines.remove(name);
        }
    }
    isoloom_spec::defaults::override_spec_with(&serde_yaml_ng::to_string(&spec)?, Some(&layer), &[])
}

/// How a machine goes into the layer.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Adding {
    /// In place of the spec's machine of that name (none of its fields kept).
    pub(crate) replaces: bool,
    /// It is the attack box ([`attack_box`]), with its screen as the layer marks it.
    pub(crate) attack_box: Option<Screen>,
}

/// The attack box's screen, as the layer marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// No mark: the run's own, if the run shows one.
    Run,
    /// A container with a desktop, whose screen the launcher carries ([`attack_box_desktop`]).
    ContainerDesktop,
    /// A VM without a desktop: none offered, its screen being a login prompt ([`attack_box_headless`]).
    Headless,
}

/// Adds machine `name`, as `machine` (its spec, as `isoloom.yml` writes a machine), to the layer,
/// as `adding` says.
pub(crate) fn add_machine(dir: &Path, name: &str, machine: Value, adding: Adding) -> Result<()> {
    let mut layer = read(dir)?.unwrap_or_else(|| Value::Mapping(Mapping::new()));
    let root = layer.as_mapping_mut().ok_or_else(|| Error::Invalid(format!("{FILE} isn't a YAML mapping")))?;
    let machines = root.entry(Value::from("machines")).or_insert_with(|| Value::Mapping(Mapping::new()));
    let machines = machines.as_mapping_mut().ok_or_else(|| Error::Invalid(format!("{FILE}: `machines` isn't a mapping")))?;
    machines.insert(Value::from(name), machine);
    if let Some(screen) = adding.attack_box {
        root.insert(Value::from(ATTACK_BOX), Value::from(name));
        let mark = match screen {
            Screen::Run => None,
            Screen::ContainerDesktop => Some(ATTACK_BOX_DESKTOP),
            Screen::Headless => Some(ATTACK_BOX_HEADLESS),
        };
        if let Some(mark) = mark {
            root.insert(Value::from(mark), Value::from(true));
        }
    }
    if adding.replaces {
        let list = root.entry(Value::from(REPLACE)).or_insert_with(|| Value::Sequence(Vec::new()));
        let list = list.as_sequence_mut().ok_or_else(|| Error::Invalid(format!("{FILE}: `{REPLACE}` isn't a list")))?;
        if !list.iter().any(|n| n.as_str() == Some(name)) {
            list.push(Value::from(name));
        }
    }
    write(dir, &layer)
}

/// The layer's machine that is the attack box, when it has one.
pub(crate) fn attack_box(dir: &Path) -> Result<Option<String>> {
    Ok(read(dir)?.and_then(|l| l.get(ATTACK_BOX).and_then(Value::as_str).map(str::to_owned)))
}

/// Whether the layer's attack box is a container with a desktop: its image has one, which its
/// Screen shows.
pub(crate) fn attack_box_desktop(dir: &Path) -> Result<bool> {
    Ok(read(dir)?.is_some_and(|l| l.get(ATTACK_BOX).is_some() && l.get(ATTACK_BOX_DESKTOP).and_then(Value::as_bool) == Some(true)))
}

/// Whether the layer's attack box is a VM without a desktop: its screen only shows a login prompt,
/// so the lab page offers none. A box added before this mark existed has none: false.
pub(crate) fn attack_box_headless(dir: &Path) -> Result<bool> {
    Ok(read(dir)?.is_some_and(|l| l.get(ATTACK_BOX).is_some() && l.get(ATTACK_BOX_HEADLESS).and_then(Value::as_bool) == Some(true)))
}

/// Takes machine `name` out of the layer (the spec's own machine of that name comes back); the
/// layer goes once it holds nothing.
pub(crate) fn remove_machine(dir: &Path, name: &str) -> Result<()> {
    let Some(mut layer) = read(dir)? else { return Ok(()) };
    if let Some(machines) = layer.get_mut("machines").and_then(Value::as_mapping_mut) {
        machines.remove(name);
        if machines.is_empty() {
            layer.as_mapping_mut().map(|m| m.remove("machines"));
        }
    }
    if layer.get(ATTACK_BOX).and_then(Value::as_str) == Some(name) {
        unmark(&mut layer);
    }
    if let Some(list) = layer.get_mut(REPLACE).and_then(Value::as_sequence_mut) {
        list.retain(|n| n.as_str() != Some(name));
        if list.is_empty() {
            layer.as_mapping_mut().map(|m| m.remove(REPLACE));
        }
    }
    if layer.as_mapping().is_none_or(Mapping::is_empty) {
        return Ok(crate::platform::fs::remove_if_present(&dir.join(FILE))?);
    }
    write(dir, &layer)
}

/// The layer, when the lab has one. One that exists but can't be read or isn't YAML is an error.
fn read(dir: &Path) -> Result<Option<Value>> {
    let unreadable = |e: &dyn std::fmt::Display| Error::Invalid(format!("the launcher's additions to this lab ({FILE}) can't be read: {e}"));
    let text = match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(&e)),
    };
    serde_yaml_ng::from_str(&text).map(Some).map_err(|e| unreadable(&e))
}

fn write(dir: &Path, layer: &Value) -> Result<()> {
    let text = serde_yaml_ng::to_string(layer).map_err(|e| Error::Invalid(format!("{FILE}: {e}")))?;
    std::fs::write(dir.join(FILE), text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "version: 1\nname: t\nnetworks: { lan: { cidr: 10.70.0.0/24 } }\nmachines:\n  web: { os: debian@12, networks: { lan: 10 } }\n";

    fn lab() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cyberctf-overlay-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("isoloom.yml"), SPEC).unwrap();
        dir
    }

    #[test]
    fn a_machine_added_is_in_the_spec_read_and_gone_once_taken_out() {
        let dir = lab();
        assert_eq!(spec_text(&dir).unwrap().unwrap(), SPEC, "no layer: the spec as published");
        let machine: Value = serde_yaml_ng::from_str("{ os: kali@rolling, networks: { lan: 249 } }").unwrap();
        add_machine(&dir, "extra", machine, Adding::default()).unwrap();
        assert_eq!(attack_box(&dir).unwrap(), None, "not the attack box");
        let spec = isoloom_spec::parse(&spec_text(&dir).unwrap().unwrap()).unwrap();
        let names: Vec<&str> = spec.machines.keys().map(String::as_str).collect();
        assert_eq!(names, ["web", "extra"]);
        assert_eq!(std::fs::read_to_string(dir.join("isoloom.yml")).unwrap(), SPEC, "never written");
        remove_machine(&dir, "extra").unwrap();
        assert!(!dir.join(FILE).exists(), "an empty layer goes");
        assert_eq!(spec_text(&dir).unwrap().unwrap(), SPEC);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_attack_boxs_screen_is_marked_in_the_layer_alone() {
        let marks = |dir: &Path| (attack_box_desktop(dir).unwrap(), attack_box_headless(dir).unwrap());
        for (screen, want) in [(Screen::ContainerDesktop, (true, false)), (Screen::Headless, (false, true)), (Screen::Run, (false, false))] {
            let dir = lab();
            let machine: Value = serde_yaml_ng::from_str("{ app: { image: kali }, networks: { lan: 249 } }").unwrap();
            add_machine(&dir, "extra", machine.clone(), Adding::default()).unwrap();
            assert_eq!(marks(&dir), (false, false), "only the attack box is marked");
            add_machine(&dir, "box", machine, Adding { attack_box: Some(screen), ..Adding::default() }).unwrap();
            assert_eq!(marks(&dir), want, "{screen:?}");
            isoloom_spec::parse(&spec_text(&dir).unwrap().unwrap()).expect("the mark never reaches the spec");
            remove_machine(&dir, "box").unwrap();
            let layer = std::fs::read_to_string(dir.join(FILE)).unwrap();
            assert!(marks(&dir) == (false, false) && !layer.contains("attack_box"), "gone with the box: {layer}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_machine_that_replaces_one_of_the_spec_keeps_none_of_its_fields() {
        let dir = lab();
        let machine: Value = serde_yaml_ng::from_str("{ os: kali@rolling, networks: { lan: 10 } }").unwrap();
        add_machine(&dir, "web", machine, Adding { replaces: true, attack_box: Some(Screen::Run) }).unwrap();
        let text = spec_text(&dir).unwrap().unwrap();
        isoloom_spec::parse(&text).unwrap();
        assert!(text.contains("kali@rolling") && !text.contains("debian@12"), "the layer's machine, not a merge: {text}");
        assert_eq!(attack_box(&dir).unwrap().as_deref(), Some("web"));
        remove_machine(&dir, "web").unwrap();
        assert!(!dir.join(FILE).exists(), "nothing left: the layer goes");
        assert_eq!(spec_text(&dir).unwrap().unwrap(), SPEC, "the spec's own machine is back");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_corrupt_layer_is_an_error_never_taken_for_none() {
        let dir = lab();
        std::fs::write(dir.join(FILE), "machines: [unclosed\n").unwrap();
        let unreadable = |e: Error| assert!(e.to_string().contains(FILE), "names the layer: {e}");
        unreadable(spec_text(&dir).unwrap_err());
        unreadable(add_machine(&dir, "extra", Value::Mapping(Mapping::new()), Adding::default()).unwrap_err());
        unreadable(attack_box(&dir).unwrap_err());
        unreadable(remove_machine(&dir, "extra").unwrap_err());
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "machines: [unclosed\n", "left as it was");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
