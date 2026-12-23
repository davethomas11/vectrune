// ============================================================================
// Shared runtime context — singleton set during boot()
// ============================================================================

import type {
  RuneApp,
  ViewNode,
  DerivedDefinition,
  ComputedDefinition,
  WatcherDefinition,
  HelperDefinition,
  ActionDefinition,
  NavigatorConfig,
  EmitterConfig,
  SeoConfig,
  OptimizerConfig,
} from './types';
import type { StateHistory } from './history';
import type { MeshCommand } from './staticmesh';
import type { PartitionManager } from './partitions';

/** Holds all shared state for the runtime. */
export interface RuneContext {
  pageTree: ViewNode;
  derivedDefinitions: Record<string, DerivedDefinition>;
  computedDefinitions?: ComputedDefinition[];
  watcherDefinitions?: WatcherDefinition[];
  helperDefinitions: Record<string, HelperDefinition>;
  actionDefinitions: Record<string, ActionDefinition>;
  /** Actions compiled ahead of time by the Rust AOT pass; absent actions use the interpreter. */
  compiledActions?: Record<string, (state: Record<string, unknown>, locals: Record<string, unknown>, rt: unknown) => void>;
  i18nData: Record<string, string>;
  app: RuneApp;
  staticMesh?: MeshCommand;
  history?: StateHistory;
  watcherSnapshots?: Map<string, string>;
  actionDepth?: number;
  runningWatchers?: boolean;
  stateVersion?: number;
  computedVersion?: number;
  logicState?: Record<string, unknown>;
  logicOwner?: string;
  isRendering: boolean;
  compactScopes?: boolean;
  guppieCheckedLiteralArrays?: boolean;
  guppieLocalArrays?: WeakSet<object>;
  guppieModelReferenceArrays?: Record<string, Record<string, string[]>>;
  guppieModelArrayFields?: WeakMap<object, Set<string>>;
  guppieModelReferences?: WeakMap<object, Set<string>>;
  guppieAction?: string;
  guppieImplicitNumbers?: Set<string>;
  guppieNumericState?: Set<string>;
  memorySubscriptions: Record<string, Set<string>>;
  navigator?: NavigatorConfig | null;
  initialState?: Record<string, unknown>;
  /** Particle emitters keyed by state name (declared via `emitter { ... }`). */
  emitters?: Record<string, EmitterConfig>;
  seo?: SeoConfig | null;
  optimizer?: OptimizerConfig | null;
  loadedChunks: Record<string, ViewNode[] | ViewNode>;
  loadingChunks: Record<string, Promise<unknown>>;
  partitionManager?: PartitionManager;
}

let _ctx: RuneContext | null = null;

/** Initialize the global runtime context. Called once during boot(). */
export function initContext(context: RuneContext): void {
  _ctx = context;
}

export function currentContext(): RuneContext | null {
  return _ctx;
}

/** Get the current runtime context. Throws if boot() hasn't been called. */
export function ctx(): RuneContext {
  if (!_ctx) throw new Error('RuneWeb context not initialized — call boot() first');
  return _ctx;
}

/** Run synchronous work in a specific game context without disturbing its host page. */
export function withContext<T>(context: RuneContext, run: () => T): T {
  const previous = _ctx;
  _ctx = context;
  try { return run(); } finally { _ctx = previous; }
}
