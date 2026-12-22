// What to offer a shopper next: every product scored against what they looked at. It compares more than it needs to,
// on purpose, so a CPU profile (Alt+p) has something to show. The lint findings are on purpose too.
const PRODUCTS = Array.from({ length: 700 }, (_, id) => ({ id, tags: tagsOf(id) }));

export function recommend(seen) {
  return rank(PRODUCTS.map((product) => ({ product, score: score(product, seen) }))).slice(0, 3);
}

function tagsOf(id) {
  return Array.from({ length: 24 }, (_, n) => `tag-${(id * 31 + n * 17) % 97}`);
}

function score(product, seen) {
  var best = 0;
  for (const id of seen) best = Math.max(best, similarity(product, PRODUCTS[id % PRODUCTS.length]));
  return best;
}

function similarity(a, b) {
  const shared = a.tags.filter((tag) => b.tags.includes(tag));
  let all = new Set([...a.tags, ...b.tags]);
  return shared.length / all.size;
}

function rank(scored) {
  return scored.sort((a, b) => b.score - a.score || a.product.id - b.product.id);
}
