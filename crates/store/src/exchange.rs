//! Selective profile exchange. Only the user-chosen file is read.
//! The returned preview owns its data so confirming it never re-opens the source.
use super::{
    Backgrounds, Error, PersonalOptions, References, Result, SCHEMA, SHARE_LIMIT, SharedProfile,
    Store, disk,
};
use std::path::Path;

/// Sharing is opt-in per category. KSS includes layout and may include user comments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileParts {
    pub style: bool,
    pub preferences: bool,
    pub bindings: bool,
    pub plugins: bool,
    pub resources: bool,
    pub shader: bool,
}

impl SharedProfile {
    /// Bound the read before decoding. Present the result as inert data only.
    pub fn preview_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = disk::local_path(path.as_ref())?;
        Self::preview(&disk::read(&path, SHARE_LIMIT)?)
    }

    /// Make a shareable snapshot with an explicitly chosen public name. Unselected
    /// fields use empty schema defaults. Review text and comments before exporting.
    /// Reject selections that exceed the wire limit after JSON escaping.
    pub fn subset(&self, name: &str, parts: ProfileParts) -> Result<Self> {
        let selected = self.overlay(
            Self {
                schema: SCHEMA,
                name: String::new(),
                kss: String::new(),
                backgrounds: Backgrounds::default(),
                options: PersonalOptions::default(),
                references: References::default(),
            },
            name,
            parts,
        )?;
        selected.encode()?;
        Ok(selected)
    }

    fn overlay(&self, mut copy: Self, name: &str, parts: ProfileParts) -> Result<Self> {
        if parts == ProfileParts::default() {
            return Err(Error::Invalid("Choose at least one profile category."));
        }
        super::label(name)?;
        self.validate()?;
        copy.name = name.into();
        if parts.style {
            copy.kss.clone_from(&self.kss);
            copy.backgrounds.clone_from(&self.backgrounds);
        }
        if parts.preferences {
            copy.options.merge(&PersonalOptions {
                fov_degrees: self.options.fov_degrees,
                sensitivity: self.options.sensitivity,
                invert_y: self.options.invert_y,
                gui_scale: self.options.gui_scale,
                ..Default::default()
            });
        }
        if parts.bindings {
            copy.options.keys.extend(self.options.keys.clone());
        }
        if parts.plugins {
            copy.references.plugins.clone_from(&self.references.plugins);
        }
        if parts.resources {
            copy.references
                .resources
                .clone_from(&self.references.resources);
        }
        if parts.shader {
            copy.references.shader.clone_from(&self.references.shader);
            copy.references
                .shader_settings
                .clone_from(&self.references.shader_settings);
        }
        Ok(copy)
    }
}

impl<Root> Store<Root> {
    /// Preview an independent named copy of a resolved local profile with selected
    /// categories from a shared profile. Present it alongside `share(base)` for review.
    /// Controls merge by key. Style and dependency selections replace entire categories,
    /// including explicit empty values. Use the style engine for `validate_style`.
    /// After confirmation pass the reviewed result to `add`, then `save`.
    pub fn preview_copy(
        &self,
        base: u64,
        name: &str,
        incoming: &SharedProfile,
        parts: ProfileParts,
        validate_style: impl FnOnce(&str) -> Result<()>,
    ) -> Result<SharedProfile> {
        let copy = incoming.overlay(self.share(base)?, name, parts)?;
        validate_style(&copy.kss)?;
        Ok(copy)
    }
}
