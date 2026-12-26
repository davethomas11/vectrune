import { ctx, initContext } from '../context';
import { StateHistory } from '../history';
import { createLogicApp } from '../logic';
import { PartitionManager, partitionManager } from '../partitions';
import { makeReactive } from '../scope';
import { guardGuppieSounds, installHost, mock } from './host';
import type { RuneApp, RuneWebConfig } from '../types';
import { guardGuppieCollections, guardGuppieFixedArrays } from '../guppie_collection';

let app: RuneApp;
let config: RuneWebConfig;
let flush: () => void;

export function boot(options: RuneWebConfig): void {
  config = options;
  flush = installHost();
  app = createLogicApp(function (this: RuneApp) { this.computeDerived(); });
  initContext({
    pageTree: config.pageTree,
    derivedDefinitions: config.derivedDefinitions,
    computedDefinitions: config.computedDefinitions || [],
    watcherDefinitions: config.watcherDefinitions || [],
    helperDefinitions: config.helperDefinitions,
    actionDefinitions: config.actionDefinitions,
    compiledActions: config.compiledActions,
    i18nData: config.i18nData,
    // Match the game hosts: snapshot only bindings referenced by each expression.
    app, history: new StateHistory(), isRendering: false, compactScopes: true, memorySubscriptions: {},
    initialState: JSON.parse(JSON.stringify(config.stateJson)),
    emitters: config.emitters || {}, loadedChunks: {}, loadingChunks: {},
    partitionManager: new PartitionManager(config.partitions),
  });
  app.state = makeReactive({ ...config.stateJson, i18n: config.i18nData });
  app.computeDerived();
  flush();
}

export function invoke(name: string, args: unknown[]): void {
  if (!name.includes('.') && !Object.prototype.hasOwnProperty.call(config.actionDefinitions, name)) {
    throw new Error(`Unknown Rune-Web action: ${name}`);
  }
  app.invokeAction(name, args);
  flush();
  app.computeDerived();
}

export function snapshot(): string {
  flush();
  const partSnap = partitionManager().snapshot();
  const rawState = (app.state && (app.state as Record<string, unknown>).__raw) || app.state;
  return JSON.stringify({ state: rawState, derived: app.derived, mock, partitions: partSnap, partials: partSnap });
}

export function restoreGuppieState(name: string, value: unknown): void {
  if (!Object.prototype.hasOwnProperty.call(app.state, name)) {
    throw new Error(`Unknown Guppie persistence state: ${name}`);
  }
  app.state[name] = value;
  app.computeDerived();
  flush();
}

export function takeAudio(): string {
  flush();
  return JSON.stringify(mock.audio.splice(0));
}

export function guppieStateSnapshot(): string {
  flush();
  const rawState = (app.state && (app.state as Record<string, unknown>).__raw) || app.state;
  return JSON.stringify(rawState) + '\n' + JSON.stringify(mock.audio.splice(0));
}

export function guppieInvoke(name: string, args: unknown[]): string {
  invoke(name, args);
  return guppieStateSnapshot();
}

export function guppieCollections(names: string[], genericNames: string[] = [], sharedNames: string[] = [], implicitNames: string[] = []): void {
  guardGuppieCollections(app.state.__raw as Record<string, unknown>, names, genericNames, sharedNames, implicitNames);
}

export function guppieFixedArrays(names: string[]): void {
  ctx().guppieCheckedLiteralArrays = true;
  ctx().guppieLocalArrays = new WeakSet();
  guardGuppieFixedArrays(app.state.__raw as Record<string, unknown>, names);
}

export function guppieSoundAssets(names: string[]): void {
  guardGuppieSounds(names);
}

export function guppieModelReferenceArrays(names: Record<string, Record<string, string[]>>): void {
  ctx().guppieModelReferenceArrays = names;
  ctx().guppieModelArrayFields = new WeakMap();
  ctx().guppieModelReferences = new WeakMap();
}

export function guppieImplicitNumbers(names: string[], numericState: string[] = []): void {
  ctx().guppieImplicitNumbers = new Set(names);
  ctx().guppieNumericState = new Set(numericState);
}

export function guppieImplicitScalars(defaults: Record<string, boolean | number | string | null>): void {
  const state = app.state.__raw as Record<string, unknown>;
  for (const [name, value] of Object.entries(defaults)) {
    if (!Object.prototype.hasOwnProperty.call(state, name)) state[name] = value;
  }
}
