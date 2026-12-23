// Execute a trusted local standalone export with the real worker message contract.
module.exports = function boot(filename) {
  const fs = require('node:fs');
  const vm = require('node:vm');
  const html = fs.readFileSync(filename, 'utf8');
  const game = JSON.parse(html.split('const GAME=')[1].split('; const MODULE=')[0]);
  const worker = Buffer.from(html.split('const WORKER="')[1].split('"')[0], 'base64').toString();
  let last, copies = 0;
  const self = {
    postMessage(data) {
      last = structuredClone(data);
      if (data.state) copies++;
    },
  };
  vm.runInNewContext(worker, { self, console, TextEncoder, TextDecoder, URL, performance, atob, btoa });
  function send(data) {
    self.onmessage({ data });
    if (last.type === 'error') throw Error(last.message);
    return last;
  }
  send({ type: 'boot', ...game.worker, persistence: game.persistence, savedState: null });
  return { send, last: () => last, copies: () => copies };
};
