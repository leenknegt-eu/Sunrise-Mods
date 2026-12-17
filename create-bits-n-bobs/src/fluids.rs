//! The industrial truss pipe, which is Create's glass fluid pipe in another skin
//! (`create::api::blocks::acts_as`): upstream's `TrussFluidPipeBlock` extends Create's
//! `AxisPipeBlock`, the straight pipe superclass of `GlassFluidPipeBlock`.
//!
//! The block has `axis` (from the `minecraft:bone_block` template) and `waterlogged`; the
//! `alt` boolean state property Create's glass pipe declares (and never changes at runtime) is
//! added so its states cover every one of Create's. Every state then reads as Create's glass
//! fluid pipe with the same property values, and Create gives its block entity type the pipe's
//! fluid transport, flows and rim attachments.

use mod_api::Registrar;

pub const INDUSTRIAL_TRUSS_PIPE: &str = "bits_n_bobs:industrial_truss_pipe";

/// The Create block upstream's truss pipe extends: a straight pipe along its `axis`
/// (`AxisPipeBlock`), as Create's glass fluid pipe is.
pub const ACTS_AS: &str = "create:glass_fluid_pipe";

pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    {
        // The pipe has its own block entity type; the port registers no other one for it. A
        // refusal leaves the block a plain block, and the game's log says why.
        let kind = r
            .block_entity_type("industrial_truss_pipe")
            .blocks(&[INDUSTRIAL_TRUSS_PIPE])
            .build();
        let _ = create::api::blocks::acts_as(r, INDUSTRIAL_TRUSS_PIPE, &kind, ACTS_AS);
    }
    #[cfg(test)]
    let _ = r;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create's glass fluid pipe declares `alt` and `waterlogged` booleans and an `x`/`y`/`z`
    /// `axis` property; `acts_as` refuses a block missing any of them when a world opens.
    #[test]
    fn the_truss_pipe_has_creates_glass_fluid_pipe_properties() {
        let text = std::fs::read_to_string(
            "data/bits_n_bobs/sunrise/block/industrial_truss_pipe.json",
        )
        .expect("the truss pipe's block data");
        let block: mod_api::serde_json::Value =
            mod_api::serde_json::from_str(&text).expect("the truss pipe's block data is JSON");
        assert_eq!(
            block["template"].as_str(),
            Some("minecraft:bone_block"),
            "the bone block template supplies `axis`"
        );
        let declared = block["state_properties"]
            .as_object()
            .expect("the truss pipe declares state properties");
        for property in ["alt", "waterlogged"] {
            assert_eq!(
                declared.get(property).and_then(|p| p["type"].as_str()),
                Some("boolean"),
                "missing boolean state property `{property}`"
            );
        }
        let default = block["default_state"]
            .as_object()
            .expect("the truss pipe declares a default state");
        for property in ["alt", "waterlogged"] {
            assert_eq!(
                default.get(property).and_then(|v| v.as_str()),
                Some("false"),
                "`{property}` should default to false"
            );
        }
        // The template already has `axis`; declaring it again would be refused.
        assert!(!declared.contains_key("axis"));
    }

    #[test]
    fn the_truss_pipe_acts_as_create_glass_fluid_pipe() {
        assert_eq!(INDUSTRIAL_TRUSS_PIPE, "bits_n_bobs:industrial_truss_pipe");
        assert_eq!(ACTS_AS, "create:glass_fluid_pipe");
    }
}
