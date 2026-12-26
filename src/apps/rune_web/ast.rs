/// Internal abstract syntax tree for Rune-Web frontends.
///
/// This module defines the normalized data structures that represent
/// the parsed `@Page`, `@Style`, and `@Logic` sections.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A complete Rune-Web frontend definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuneWebFrontend {
    /// Compiled VectorMetal modules, keyed by their declared names.
    #[serde(skip)]
    pub vectormetal_modules: std::collections::BTreeMap<String, String>,
    /// Browser-safe datasource settings; native paths and secrets are excluded.
    #[serde(default)]
    pub data_sources: serde_json::Value,
    /// Browser-safe `@WebLLM` settings (`null` when the page does not use local AI).
    #[serde(default)]
    pub web_llm: serde_json::Value,
    /// Browser-safe `@MidiController` settings (`null` when the page does not use Web MIDI).
    #[serde(default)]
    pub midi_controller: serde_json::Value,
    /// Declared `@Partition/<name>` metadata manifest (lazy on-demand partial descriptors).
    #[serde(default)]
    pub partitions: serde_json::Value,
    /// All page views, keyed by name (e.g., "tic-tac-toe")
    pub page_views: HashMap<String, PageDefinition>,

    /// All reusable component views, keyed by name (e.g., "HeroBanner")
    pub component_definitions: HashMap<String, ComponentDefinition>,

    /// All style definitions, keyed by name (e.g., "game")
    pub style_definitions: HashMap<String, StyleDefinition>,

    /// All logic definitions, keyed by name (e.g., "game")
    pub logic_definitions: HashMap<String, LogicDefinition>,

    /// All i18n locale bundles, keyed by locale code (e.g., "en_us")
    pub i18n_sections: HashMap<String, I18nSection>,

    /// URL Navigation state synchronization (from `@Navigator`)
    pub navigator: Option<NavigatorDefinition>,

    /// SEO configuration and route metadata (from `@SEO` and `@SEO/<route>`)
    pub seo: Option<SeoDefinition>,

    /// Optimizer configuration for code splitting and on-demand XHR loading (from `@Optimizer`)
    pub optimizer: Option<OptimizerDefinition>,

    /// Programmable sound effect definitions, keyed by name (from `@Sound` and `@Sound/<name>`)
    pub sounds: HashMap<String, SoundDefinition>,

    /// Background chiptune music definitions, keyed by name (from `@Music` and `@Music/<name>`)
    pub music: HashMap<String, MusicDefinition>,
}

/// Sound filter definition for noise and synth shaping.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SoundFilterDefinition {
    /// "lowpass", "highpass", "bandpass"
    pub filter_type: String,
    pub start_freq: f64,
    pub end_freq: f64,
}

/// Sound definition from `@Sound` or `@Sound/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SoundDefinition {
    /// Waveform: "sawtooth", "square", "triangle", "sine", "noise"
    pub wave: String,
    /// Starting frequency in Hz
    pub freq_start: Option<f64>,
    /// Ending frequency in Hz (for sweeps)
    pub freq_end: Option<f64>,
    /// Duration in seconds (e.g. 0.12)
    pub duration: f64,
    /// Time in seconds for a tone or noise sweep to reach full volume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    /// Volume gain (0.0 to 1.0)
    pub volume: f64,
    /// Pitch sweep curve: "exponential" or "linear"
    pub curve: String,
    /// Optional filter configuration (for noise explosions, wind, etc.)
    pub filter: Option<SoundFilterDefinition>,
    /// Optional rotating pitch list (e.g. for footstep sequences)
    pub notes: Vec<f64>,
    /// Optional sequence note pairs with durations [(freq, duration_sec)]
    pub sequence: Vec<(f64, f64)>,
}

/// Background music definition from `@Music` or `@Music/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MusicDefinition {
    /// Sound chip style: "8bit", "chiptune", "synth"
    pub music_type: String,
    /// Tempo in BPM (e.g. 140)
    pub tempo: f64,
    /// Time signature (e.g. "4/4", "3/4", "6/8")
    pub time_signature: Option<String>,
    /// Number of bars / measures
    pub bars: Option<usize>,
    /// Whether track loops indefinitely
    pub loop_track: bool,
    /// Master track volume (0.0 to 1.0)
    pub volume: f64,
    /// Lead melody track (notes string e.g. "C4:8 D4:8 E4:4")
    pub lead: Option<String>,
    /// Bass track
    pub bass: Option<String>,
    /// Percussion track (e.g. "kick:4 snare:4")
    pub drums: Option<String>,
    /// Dynamic or custom instrument tracks (e.g. "chords", "arp", "lead2")
    #[serde(default)]
    pub tracks: HashMap<String, String>,
    /// Reusable, bar-aligned sections and their ordered song form.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub sections: HashMap<String, MusicSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangement: Vec<MusicCue>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub instruments: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub voices: HashMap<String, super::voices::VoiceDefinition>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub sampled_voices: HashMap<String, super::sampled_voices::SampledVoiceDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_effects: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_effects: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MusicSection {
    pub bars: f64,
    #[serde(flatten)]
    pub tracks: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum MusicCue {
    Section(String),
    Repeat { section: String, repeat: f64 },
}

/// Optimizer configuration from `@Optimizer`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct OptimizerDefinition {
    /// "on", "auto", "lazy", or "off"
    pub dynamic_xhr: String,
    /// Whether to background pre-load all route chunks while on the main page
    pub pre_load: bool,
    /// Base URL path for route chunks (defaults to "/assets/routes")
    pub chunk_path: String,
}

impl OptimizerDefinition {
    pub fn is_active(&self) -> bool {
        self.dynamic_xhr == "on" || self.dynamic_xhr == "auto" || self.dynamic_xhr == "lazy"
    }

    pub fn is_automatic(&self) -> bool {
        self.dynamic_xhr == "on" || self.dynamic_xhr == "auto"
    }
}

/// SEO configuration for an individual route or page.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SeoRouteConfig {
    /// Page title displayed in browser tab and social link previews
    pub title: Option<String>,
    /// Meta description for search engines and social card previews
    pub description: Option<String>,
    /// OpenGraph and Twitter card preview image URL
    pub image: Option<String>,
}

/// Global SEO definition from `@SEO` and `@SEO/<route>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct SeoDefinition {
    /// Default application title
    pub title: Option<String>,
    /// Default meta description
    pub description: Option<String>,
    /// Default social preview image URL
    pub image: Option<String>,
    /// Route-specific SEO overrides, keyed by route name (e.g. "games", "vectworms")
    pub routes: HashMap<String, SeoRouteConfig>,
}

/// A navigator definition for URL state synchronization (from `@Navigator`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigatorDefinition {
    /// The reactive state property bound to URL (e.g. "activePage")
    pub bind: String,
    /// Navigation mode: "auto", "query", "hash", or "path" (defaults to "auto")
    pub mode: String,
    /// Parameter name in query string or hash prefix (e.g. "page", defaults to "page")
    pub param: String,
    /// Optional state property for the decoded fragment in path or query mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment: Option<String>,
}

/// An i18n locale bundle from `@I18N/<locale>`.
///
/// Each locale bundle holds named translation groups:
/// ```text
/// @I18N/en_us
/// Nav {
///     home = "Home"
///     about = "About"
/// }
/// ```
/// Translations are referenced in view strings as `{i18n.Nav.home}` or `%i18n.Nav.home%`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I18nSection {
    /// Translation groups, keyed by group name (e.g., "Nav").
    /// Each group maps translation keys to localized strings.
    pub groups: HashMap<String, HashMap<String, String>>,
}

/// Peer connection settings resolved from `@StaticMesh/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StaticMeshDefinition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handshake_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_origin: Option<String>,
    pub stun_servers: Vec<String>,
    pub on_link: Option<String>,
    pub on_connected: Option<String>,
    pub on_disconnected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_reconnecting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_reconnect_failed: Option<String>,
    pub on_message: Option<String>,
    pub on_error: Option<String>,
}

/// A page definition from `@Page/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct PageDefinition {
    /// Human-readable page title
    pub title: String,

    /// Meta description for SEO and social previews
    pub description: Option<String>,

    /// References to style definitions to apply (in cascade order)
    #[serde(default)]
    pub style_refs: Vec<String>,

    /// Reference to the logic definition for client behavior
    pub logic_ref: Option<String>,

    /// Optional client-only action to run after the initial render.
    pub on_mount: Option<String>,

    /// Include the optional VectorMetal browser loader.
    #[serde(default)]
    pub vectormetal: bool,

    #[serde(default)]
    pub static_mesh: Option<StaticMeshDefinition>,

    /// Inline state variables
    pub state: HashMap<String, String>,

    /// The view tree structure
    pub view_tree: ViewNode,
}

/// A declared prop for a `@Component/<name>`.
///
/// Props ending with `?` in the source are optional; all others are required.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropDeclaration {
    /// The prop name without any trailing `?`.
    pub name: String,
    /// `true` when the prop was declared with a trailing `?` (e.g., `name?`).
    pub required: bool,
}

/// A reusable component definition from `@Component/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ComponentDefinition {
    /// Declared props (from `props: [name, id?, ...]`).
    /// When `None`, the component declares no props and no validation is performed.
    /// When `Some(vec)`, each required prop must be passed at every invocation site.
    pub props: Option<Vec<PropDeclaration>>,

    /// Inline state variables
    pub state: HashMap<String, String>,

    /// The component's normalized view tree.
    pub view_tree: ViewNode,
}

/// A single node in the page view tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub enum ViewNode {
    /// An element: `<tag .class #id attr="value" event="handler">`
    Element {
        tag: String,
        classes: Vec<String>,
        id: Option<String>,
        attrs: HashMap<String, String>,
        events: HashMap<String, String>,
        text: Option<String>,
        for_each: Option<ForEachDefinition>,
        children: Vec<ViewNode>,
    },

    /// A loop: `each name, index in list: ...`
    Loop {
        item_name: String,
        index_name: Option<String>,
        collection: String,
        body: Vec<ViewNode>,
    },

    /// A conditional: `if condition: ...` with optional `else if:` / `elif:` / `else:`
    Conditional {
        condition: String,
        body: Vec<ViewNode>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        else_branches: Vec<ViewConditionalBranch>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        else_body: Vec<ViewNode>,
    },

    /// A match switch: `match expression: ...`
    Match {
        expression: String,
        cases: Vec<MatchCase>,
    },

    /// A component invocation scope: injects props as locals before rendering the body.
    /// Props are static string values passed at the component invocation site.
    ComponentScope {
        /// Prop values passed at the invocation site, e.g., `title="Hello"`
        props: HashMap<String, String>,

        /// The expanded component view tree
        body: Box<ViewNode>,
    },

    /// A memory binding: `var = get-memory key`
    /// Reads `key` from server memory into a local variable `var` for child nodes.
    MemoryBinding {
        /// The local variable name to bind the memory value to
        var: String,
        /// The memory key to read from
        key: String,
        /// Child nodes rendered with `var` in scope
        body: Vec<ViewNode>,
    },

    /// HTML comment (not escaped)
    Comment(String),

    /// Raw text content
    Text(String),

    /// A lazy route chunk loaded on-demand via network request (from `@Optimizer dynamic_xhr = on/auto`)
    LazyRoute {
        route: String,
        chunk_url: String,
        fallback: Vec<ViewNode>,
    },
}

/// A style definition from `@Style/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[allow(dead_code)]
pub struct StyleDefinition {
    /// Design tokens: repeated values like colors, sizes
    pub tokens: HashMap<String, String>,

    /// Reusable style presets: named groups of properties
    pub presets: HashMap<String, HashMap<String, String>>,

    /// CSS rules, keyed by selector
    pub rules: HashMap<String, HashMap<String, String>>,

    /// Responsive overrides in source order, applied after the base rules.
    /// Authored as `responsive:` with media conditions such as
    /// `(max-width: 640px):` containing the same selector/property syntax as `rules:`.
    #[serde(default)]
    pub responsive: Vec<ResponsiveStyleRule>,

    /// Fullscreen overrides applied when running in fullscreen mode.
    /// Authored as `fullscreen:` containing selector/property rules.
    #[serde(default)]
    pub fullscreen: HashMap<String, HashMap<String, String>>,
}

impl StyleDefinition {
    /// Merge another style into this one; later tokens, presets, and rule properties win.
    pub fn merge_from(&mut self, other: &StyleDefinition) {
        for (k, v) in &other.tokens {
            self.tokens.insert(k.clone(), v.clone());
        }
        for (k, props) in &other.presets {
            self.presets
                .entry(k.clone())
                .or_default()
                .extend(props.iter().map(|(pk, pv)| (pk.clone(), pv.clone())));
        }
        for (selector, props) in &other.rules {
            self.rules
                .entry(selector.clone())
                .or_default()
                .extend(props.iter().map(|(pk, pv)| (pk.clone(), pv.clone())));
        }
        self.responsive.extend(other.responsive.iter().cloned());
        for (selector, props) in &other.fullscreen {
            self.fullscreen
                .entry(selector.clone())
                .or_default()
                .extend(props.iter().map(|(pk, pv)| (pk.clone(), pv.clone())));
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponsiveStyleRule {
    pub condition: String,
    pub rules: HashMap<String, HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewConditionalBranch {
    pub condition: String,
    pub body: Vec<ViewNode>,
}

/// A logic definition from `@Logic/<name>`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[allow(dead_code)]
pub struct LogicDefinition {
    /// Local state variables with initial values
    pub state: HashMap<String, String>,

    /// Style names attached by mounted `@Module` definitions (in attachment order)
    #[serde(default)]
    pub style_refs: Vec<String>,

    /// Template locals / constants (not exported to public stateJson)
    #[serde(default)]
    pub locals: HashMap<String, String>,

    /// Derived values computed from state (legacy `derive:` block)
    pub derived: HashMap<String, DerivedDefinition>,

    /// Ordered reactive computed expressions (`computed:` block)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computed: Vec<ComputedDefinition>,

    /// Reactive state watchers (`watch a, b:` blocks)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watchers: Vec<WatcherDefinition>,

    /// Helper functions scoped to this logic block
    pub helpers: HashMap<String, HelperDefinition>,

    /// Named action handlers (event handlers, lifecycle)
    pub actions: HashMap<String, ActionDefinition>,

    /// Periodic timer ticker (e.g., "tick 40ms")
    pub timer: Option<String>,

    /// Key bindings mapping key name or code to action invocation (e.g. "Digit1" -> "setToolMode('select')")
    pub keys: HashMap<String, String>,

    /// Opt out of Rust AOT compilation via `aot = disabled` (default: false -> AOT enabled).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aot_disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputedDefinition {
    pub name: String,
    pub expression: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatcherDefinition {
    pub targets: Vec<String>,
    pub steps: Vec<ActionStep>,
}

/// A single action handler.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[allow(dead_code)]
pub struct ActionDefinition {
    /// Parameters (e.g., from `action play(index):`)
    pub params: Vec<String>,

    /// Body steps (raw Rune-like code for now)
    pub steps: Vec<ActionStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForEachDefinition {
    pub item_name: String,
    pub index_name: Option<String>,
    pub collection: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedDefinition {
    pub source: String,
    pub cases: Vec<DerivedCase>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedCase {
    pub matcher: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HelperDefinition {
    pub params: Vec<String>,
    pub body: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ActionStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionMatchCase {
    pub pattern: String,
    pub steps: Vec<ActionStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionConditionalBranch {
    pub condition: String,
    pub steps: Vec<ActionStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ActionStep {
    Statement(String),
    Conditional {
        condition: String,
        steps: Vec<ActionStep>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        else_branches: Vec<ActionConditionalBranch>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        else_steps: Vec<ActionStep>,
    },
    ForLoop {
        item_name: String,
        index_name: Option<String>,
        collection: String,
        steps: Vec<ActionStep>,
    },
    Match {
        expression: String,
        cases: Vec<ActionMatchCase>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchCase {
    pub matcher: String,
    pub body: Vec<ViewNode>,
}
