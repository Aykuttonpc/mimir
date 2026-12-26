'use strict';

// Bütün metin textContent ile yazılır; karşı taraftan gelen hiçbir şey HTML olarak yorumlanmaz.
function el(tag, props = {}, ...children) {
  const { on, ...rest } = props;
  const node = Object.assign(document.createElement(tag), rest);
  for (const [name, handler] of Object.entries(on ?? {})) node.addEventListener(name, handler);
  node.append(...children.filter((c) => c != null));
  return node;
}

const message = (e) => e?.message ?? String(e);
