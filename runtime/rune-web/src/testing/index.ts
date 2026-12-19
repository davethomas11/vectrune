import { initContext } from '../context';
import { StateHistory } from '../history';
import { createLogicApp } from '../logic';
import { PartitionManager, partitionManager } from '../partitions';
import { makeReactive } from '../scope';
import { installHost, mock } from './host';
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
  return JSON.stringify({ state: app.state, derived: app.derived, mock, partitions: partSnap, partials: partSnap });
}

export function takeAudio(): string {
  flush();
  return JSON.stringify(mock.audio.splice(0));
}

export function guppieCollections(names: string[], genericNames: string[] = [], sharedNames: string[] = []): void {
  guardGuppieCollections(app.state.__raw as Record<string, unknown>, names, genericNames, sharedNames);
}

export function guppieFixedArrays(names: string[]): void {
  guardGuppieFixedArrays(app.state.__raw as Record<string, unknown>, names);
}
