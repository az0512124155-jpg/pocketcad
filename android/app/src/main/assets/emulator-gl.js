(() => {
  'use strict';
  if (window.top !== window) return;
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (type, options) {
    return type === 'webgl2'
      ? original.call(this, type, { ...options, antialias: false })
      : original.apply(this, arguments);
  };
})();
