(() => {
  'use strict';
  if (window.top !== window || !window.PocketCadExport) return;

  const bridge = window.PocketCadExport;
  const originalClick = HTMLAnchorElement.prototype.click;
  const chunkSize = 128 * 1024;
  let transferring = false;

  function send(message) {
    return new Promise((resolve, reject) => {
      const timeout = setTimeout(() => {
        bridge.onmessage = null;
        reject(new Error('Android export timed out'));
      }, 10000);
      bridge.onmessage = event => {
        clearTimeout(timeout);
        bridge.onmessage = null;
        if (event.data === 'ok') resolve();
        else reject(new Error('Android declined the export'));
      };
      bridge.postMessage(JSON.stringify(message));
    });
  }

  async function save(response, name) {
    try {
      const blob = await (await response).blob();
      await send({kind: 'start', name, size: blob.size});
      for (let offset = 0; offset < blob.size; offset += chunkSize) {
        const bytes = new Uint8Array(await blob.slice(offset, offset + chunkSize).arrayBuffer());
        let binary = '';
        for (let i = 0; i < bytes.length; i += 8192) {
          binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
        }
        await send({kind: 'chunk', data: btoa(binary)});
      }
      await send({kind: 'finish'});
    } catch (error) {
      console.warn('PocketCAD:', error);
    } finally {
      transferring = false;
    }
  }

  HTMLAnchorElement.prototype.click = function () {
    if (!this.href.startsWith('blob:') || !this.download) {
      return originalClick.call(this);
    }
    if (transferring) return;
    transferring = true;
    // Start reading before the editor revokes its temporary object URL.
    void save(fetch(this.href), this.download);
  };
})();
