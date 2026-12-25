//! Single source-of-truth keyboard-only command registry shared by Web UI (`/api/keymap`) and Ratatui TUI.
//!
//! Designed for Omarchy/Hyprland compatibility:
//! - Zero `Super` bindings (belongs to Hyprland/Omarchy)
//! - Zero browser-reserved `Ctrl+W/T/N/Tab`
//! - Modal Normal/Insert isolation so typing never fires chords.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandDef {
    pub id: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    pub keys: &'static str,
    pub description: &'static str,
}

pub fn command_registry() -> Vec<CommandDef> {
    vec![
        CommandDef { id: "palette.open", title: "Command Palette", group: "Global", keys: "Ctrl+K / :", description: "Open fuzzy command & view palette" },
        CommandDef { id: "search.focus", title: "Search Vault", group: "Global", keys: "/", description: "Focus hybrid FTS5 + Triple + Graph search" },
        CommandDef { id: "theme.cycle", title: "Switch Theme", group: "Global", keys: "T", description: "Cycle Titanium, Charcoal, Holodeck, E-Ink & Omarchy themes" },
        CommandDef { id: "help.toggle", title: "Keyboard Help", group: "Global", keys: "?", description: "Show all keyboard bindings for this view" },
        CommandDef { id: "go.factbook", title: "World Factbook", group: "Navigate", keys: "g f", description: "Open CIA World Factbook dossiers & country comparison" },
        CommandDef { id: "go.globe", title: "3D Globe & Map", group: "Navigate", keys: "g m", description: "Open offline 3D Globe, 2D Map & nearest-POI panel" },
        CommandDef { id: "go.graph", title: "Knowledge Graph", group: "Navigate", keys: "g g", description: "Open interactive force-directed Property Graph & Louvain clusters" },
        CommandDef { id: "go.triples", title: "Ternary Triple Index", group: "Navigate", keys: "g t", description: "Query SPO / POS / OSP triple index across all installed packs" },
        CommandDef { id: "go.playbooks", title: "Playbooks & Exports", group: "Navigate", keys: "g p", description: "Open action cards, Manila Envelope, CHIRP & Zero-JS exports" },
        CommandDef { id: "go.packs", title: "Pack Store & Builder", group: "Navigate", keys: "g l", description: "Configure packs, import Parquet/JSONL/CSV/MD/ZIM or add torrent feeds" },
        CommandDef { id: "go.chat", title: "Agentic Copilot", group: "Navigate", keys: "g c", description: "Toggle Built-in / BYO Local AI Chat & MCP approval drawer" },
        CommandDef { id: "go.tools", title: "Offline Intel Tools", group: "Navigate", keys: "g o", description: "Open freeze-style offline analyzers (leak_scan, email_header, codec_kit)" },
        CommandDef { id: "go.system", title: "System & Air-Gap", group: "Navigate", keys: "g s", description: "Inspect Air-Gap ceiling, Local AI endpoints, themes & vault stats" },
        CommandDef { id: "emerg.numbers", title: "Emergency Numbers", group: "Emergency", keys: "e e", description: "Show country emergency numbers immediately" },
        CommandDef { id: "emerg.hospital", title: "Nearest Hospital", group: "Emergency", keys: "e h", description: "Find nearest indexed hospital with distance & bearing" },
        CommandDef { id: "emerg.water", title: "Nearest Water", group: "Emergency", keys: "e w", description: "Find nearest indexed water source & disinfection card" },
        CommandDef { id: "emerg.shelter", title: "Nearest Shelter", group: "Emergency", keys: "e s", description: "Find nearest indexed shelter / assembly area" },
        CommandDef { id: "spatial.toggle", title: "Toggle 2D / 3D Globe", group: "Map/Globe", keys: "p", description: "Switch between 3D Orthographic Globe and 2D Equirectangular Map" },
        CommandDef { id: "nav.move", title: "Move / Pan", group: "Navigation", keys: "h j k l", description: "Move selection or pan Globe/Map without a mouse" },
        CommandDef { id: "cite.jump", title: "Inspect Citation", group: "Reader", keys: "1 - 9", description: "Jump directly to numbered citation passage" },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn keymap_has_no_duplicate_ids_or_hyprland_super_collisions() {
        let cmds = command_registry();
        let mut ids = HashSet::new();
        for c in &cmds {
            assert!(ids.insert(c.id), "duplicate command id: {}", c.id);
            assert!(
                !c.keys.to_ascii_lowercase().contains("super"),
                "Super key forbidden (Hyprland/Omarchy conflict): {}",
                c.keys
            );
        }
    }
}
