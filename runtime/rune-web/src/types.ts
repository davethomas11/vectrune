// ============================================================================
// Type definitions for the Rune-Web runtime
// ============================================================================

import type { FilterLfoConfig } from './filter_lfo';

/** A node in the view tree (page AST). */
export interface ViewNode {
  Element?: ElementNode;
  Loop?: LoopNode;
  ComponentScope?: ComponentScopeNode;
  MemoryBinding?: MemoryBindingNode;
  Conditional?: ConditionalNode;
  Match?: MatchNode;
  Text?: string;
  Comment?: string;
  LazyRoute?: LazyRouteNode;
}

/** Lazy route node loaded on-demand via network request. */
export interface LazyRouteNode {
  route: string;
  chunk_url: string;
  fallback?: ViewNode[];
}

export interface ElementNode {
  tag: string;
  classes: string[];
  id: string | null;
  attrs: Record<string, string>;
  events: Record<string, string>;
  text: string | null;
  for_each: ForEachDef | null;
  children: ViewNode[];
}

export interface LoopNode {
  item_name: string;
  index_name: string | null;
  collection: string;
  body: ViewNode[];
}

export interface ComponentScopeNode {
  props: Record<string, string>;
  body: ViewNode;
}

export interface MemoryBindingNode {
  key: string;
  var: string;
  body: ViewNode[];
}

export interface ConditionalNode {
  condition: string;
  body: ViewNode[];
  else_branches?: Array<{ condition: string; body: ViewNode[] }>;
  else_body?: ViewNode[];
}

export interface MatchCase {
  matcher: string;
  body: ViewNode[];
}

export interface MatchNode {
  expression: string;
  cases: MatchCase[];
}

export interface ForEachDef {
  item_name: string;
  index_name: string | null;
  collection: string;
}

export interface DerivedCase {
  matcher: string;
  value: string;
}

export interface DerivedDefinition {
  source: string;
  cases: DerivedCase[];
}

export interface HelperDefinition {
  params: string[];
  body: string[];
  steps?: ActionStep[];
  scope?: string;
  private?: boolean;
  entity?: Record<string, string>;
}

export interface ActionMatchCase {
  pattern: string;
  steps: ActionStep[];
}

export interface ComputedDefinition {
  name: string;
  expression: string;
}

export interface WatcherDefinition {
  targets: string[];
  steps: ActionStep[];
}

export interface ActionStep {
  Statement?: string;
  Conditional?: {
    condition: string;
    steps: ActionStep[];
    else_branches?: Array<{ condition: string; steps: ActionStep[] }>;
    else_steps?: ActionStep[];
  };
  ForLoop?: {
    item_name: string;
    index_name: string | null;
    collection: string;
    steps: ActionStep[];
  };
  Match?: {
    expression: string;
    cases: ActionMatchCase[];
  };
}

export interface ActionDefinition {
  params: string[];
  steps: ActionStep[];
  scope?: string;
  private?: boolean;
}

/** Navigator configuration for URL state synchronization. */
export interface NavigatorConfig {
  bind: string;
  mode?: 'auto' | 'query' | 'hash' | 'path';
  param?: string;
  fragment?: string;
}

/** Particle emitter settings declared with `name = emitter { ... }` in state. */
export interface EmitterConfig {
  /** Ticks each particle lives (default 14). */
  life?: number;
  /** Velocity multiplier applied every step (default 0.92). */
  friction?: number;
  /** Added to vy every step (default 0). */
  gravity?: number;
  /** Particle size in px: a number or [min, max] (default [3, 5]). */
  size?: number | [number, number];
  /** Default burst speed (default 7). */
  speed?: number;
  /** Default particles per burst (default 8). */
  count?: number;
  /** Default particle color (default "#ffffff"). */
  color?: string;
}

/** SEO configuration for a specific route. */
export interface SeoRouteConfig {
  title?: string;
  description?: string;
  image?: string;
}

/** Global SEO configuration from `@SEO`. */
export interface SeoConfig {
  title?: string;
  description?: string;
  image?: string;
  routes?: Record<string, SeoRouteConfig>;
}

/** Optimizer configuration from `@Optimizer`. */
export interface OptimizerConfig {
  dynamic_xhr?: 'on' | 'auto' | 'lazy' | 'off' | string;
  pre_load?: boolean;
  chunk_path?: string;
}

/** Filter definition for sound effects. */
export interface SoundFilterConfig {
  filter_type: 'lowpass' | 'highpass' | 'bandpass' | string;
  start_freq: number;
  end_freq: number;
}

/** Programmable sound definition from `@Sound`. */
export interface SoundDefinition {
  wave?: 'sawtooth' | 'square' | 'triangle' | 'sine' | 'noise' | string;
  freq_start?: number | null;
  freq_end?: number | null;
  duration?: number;
  attack?: number;
  volume?: number;
  curve?: 'exponential' | 'linear' | string;
  filter?: SoundFilterConfig | null;
  notes?: number[];
  sequence?: [number, number][];
}

export interface ReverbEffectConfig {
  decay?: number;
  wet?: number;
  pre_delay?: number;
  reverse?: boolean;
  filter?: number;
  tracks?: string[];
  channels?: string[];
}

export interface DelayEffectConfig {
  time?: number;
  feedback?: number;
  wet?: number;
  damping?: number;
  filter?: number;
  tracks?: string[];
  channels?: string[];
}

export interface FilterEffectConfig {
  channels?: string[];
  tracks?: string[];
  type?: 'lowpass' | 'highpass' | 'bandpass' | 'notch';
  cutoff?: number;
  frequency?: number;
  q?: number;
  resonance?: number;
  lfo?: FilterLfoConfig;
}

export interface CrushEffectConfig {
  channels?: string[];
  tracks?: string[];
  bits?: number;
  drive?: number;
  wet?: number;
}

export interface ChorusEffectConfig {
  channels?: string[];
  tracks?: string[];
  rate?: number;
  depth?: number;
  delay?: number;
  wet?: number;
}

export interface TrackEffects {
  reverb?: number;
  delay?: number;
  chorus?: number;
  filter?: number;
  crush?: number;
  drive?: number;
}

export interface MusicEffectsConfig {
  channels?: string[];
  reverb?: ReverbEffectConfig;
  delay?: DelayEffectConfig;
  filter?: FilterEffectConfig;
  crush?: CrushEffectConfig;
  drive?: CrushEffectConfig;
  chorus?: ChorusEffectConfig;
  tracks?: Record<string, TrackEffects>;
}

/** Background music definition from `@Music`. */
export interface VoiceEnvelope {
  attack: number; decay: number; sustain: number; release: number;
}
export interface VoiceFilter {
  type: 'lowpass' | 'highpass' | 'bandpass' | 'notch';
  cutoff: number; q: number; start?: number; attack: number;
  lfo?: FilterLfoConfig;
}
export interface VoiceFm {
  ratio: number;
  depth: number;
  envelope: VoiceEnvelope;
}
export interface VoiceDefinition {
  volume: number;
  envelope: VoiceEnvelope;
  envelopes: Record<string, VoiceEnvelope>;
  layers: Array<{
    kind: 'oscillator' | 'noise';
    wave?: 'sine' | 'triangle' | 'sawtooth' | 'square';
    ratio: number; detune: number; level: number;
    envelope?: string; filter?: VoiceFilter;
  }>;
  filter?: VoiceFilter;
  vibrato?: { rate: number; depth: number; delay: number; attack: number };
  fm?: VoiceFm;
  effects?: { filter: VoiceFilter };
}

export type PcmStep =
  | { op: 'harmonics'; weights: number[]; ratio: number; level: number; attack: number; cutoff?: number }
  | { op: 'pluck'; brightness: number; damping: number; pick: number; level: number }
  | { op: 'chiff'; freq: number; q: number; decay: number; level: number }
  | { op: 'air'; freq: number; q: number; level: number; attack: number }
  | { op: 'formant'; kind: 'peaking' | 'bandpass' | string; freq: number; q: number; gain: number }
  | { op: 'body'; freq: number; q: number; mix: number }
  | { op: 'filter'; kind: 'lowpass' | 'bandpass' | string; cutoff: number; q: number }
  | { op: 'normalize'; peak: number };

export type SampleSource =
  | { kind: 'encoded'; format: string; data_base64: string }
  | {
      kind: 'procedural';
      model: 'plucked_string' | 'wind_reed' | 'bagpipe' | 'bowed_string' | 'horn' | string;
      duration: number;
      brightness: number;
      damping: number;
      breath: number;
      body: number;
      drone: number;
    }
  | {
      kind: 'pcm';
      duration: number;
      steps: PcmStep[];
    };

export interface SampledZone {
  root_hz: number;
  low_hz?: number;
  high_hz?: number;
  loop_start?: number;
  loop_end?: number;
  gain: number;
  tuning: number;
  source: SampleSource;
}

export interface SampledVoiceDefinition {
  volume: number;
  envelope: VoiceEnvelope;
  filter?: VoiceFilter;
  vibrato?: { rate: number; depth: number; delay: number; attack: number };
  effects?: { filter: VoiceFilter };
  zones: SampledZone[];
}

export interface MusicDefinition {
  music_type?: '8bit' | 'chiptune' | 'synth' | string;
  tempo?: number;
  time_signature?: string | null;
  bars?: number | null;
  loop_track?: boolean;
  volume?: number;
  lead?: string | null;
  bass?: string | null;
  drums?: string | null;
  tracks?: Record<string, string | { instrument?: string; notes?: string; volume?: number; pan?: number; muted?: boolean }> | null;
  sections?: Record<string, { bars: number; [channel: string]: string | number }>;
  arrangement?: Array<string | { section: string; repeat: number }>;
  instruments?: Record<string, string>;
  voices?: Record<string, VoiceDefinition>;
  sampled_voices?: Record<string, SampledVoiceDefinition>;
  effects?: MusicEffectsConfig | null;
  master_effects?: MusicEffectsConfig | null;
  track_effects?: Record<string, TrackEffects> | null;
  reverb?: ReverbEffectConfig | null;
  delay?: DelayEffectConfig | null;
  filter?: FilterEffectConfig | null;
  crush?: CrushEffectConfig | null;
  chorus?: ChorusEffectConfig | null;
}

/** Configuration passed to boot(). */
export interface RuneWebConfig {
  onMount?: string | null;
  webLlm?: import('./webllm').WebLlmConfig | null;
  midiController?: import('./midi').MidiControllerConfig | null;
  dataSources?: Record<string, import('./datasource').DataSource>;
  pageTree: ViewNode;
  derivedDefinitions: Record<string, DerivedDefinition>;
  computedDefinitions?: ComputedDefinition[];
  watcherDefinitions?: WatcherDefinition[];
  helperDefinitions: Record<string, HelperDefinition>;
  actionDefinitions: Record<string, ActionDefinition>;
  compiledActions?: Record<string, (state: Record<string, unknown>, locals: Record<string, unknown>, rt: unknown) => void>;
  i18nData: Record<string, string>;
  stateJson: Record<string, unknown>;
  wsEndpoint?: string;
  timer?: string | null;
  keys?: Record<string, string>;
  navigator?: NavigatorConfig | null;
  emitters?: Record<string, EmitterConfig>;
  seo?: SeoConfig | null;
  optimizer?: OptimizerConfig | null;
  sounds?: Record<string, SoundDefinition>;
  music?: Record<string, MusicDefinition>;
  partitions?: Record<string, import('./partitions').PartitionDescriptor>;
}

/** The application object exposed as window.runeWebApp. */
export interface RuneApp {
  state: Record<string, unknown>;
  derived: Record<string, unknown>;
  loadedChunks?: Record<string, ViewNode[] | ViewNode>;
  loadChunk?: (route: string, chunkUrl: string) => Promise<unknown>;
  preloadChunks?: () => void;
  computeDerived: () => void;
  render: () => void;
  invokeAction: (name: string, args: unknown[], locals?: Record<string, unknown>) => void;
  startTimer?: (action: string, ms: number) => void;
  stopTimer?: () => void;
  playSound?: (type: string, arg?: unknown) => void;
  playMusic?: (track: string) => void;
  stopMusic?: () => void;
  pauseMusic?: () => void;
  resumeMusic?: () => void;
}

/** A scope is just a flat object of key→value bindings. */
export type Scope = Record<string, unknown>;
