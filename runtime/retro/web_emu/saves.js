// Battery saves for the retro-web-emu page. When the page closes, EmulatorJS (4.2.3) unmounts its
// save folder, which erases the copy the browser keeps, so that step is skipped here. Saves are
// written out every few seconds instead.
(() => {
  window.addEventListener("beforeunload", event => event.stopImmediatePropagation());
  setInterval(() => {
    const emulator = window.EJS_emulator;
    if (emulator && emulator.started && emulator.gameManager) emulator.gameManager.saveSaveFiles();
  }, 3000);
})();
