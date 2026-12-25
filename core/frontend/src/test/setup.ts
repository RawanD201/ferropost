// Provide a standards-compliant localStorage for tests
// happy-dom v20 has a Proxy-based localStorage that causes issues with
// @vue/devtools-kit and direct localStorage.clear() calls
const store = new Map<string, string>()

const localStorageMock: Storage = {
  getItem: (key: string) => store.get(key) ?? null,
  setItem: (key: string, value: string) => { store.set(key, String(value)) },
  removeItem: (key: string) => { store.delete(key) },
  clear: () => { store.clear() },
  get length() { return store.size },
  key: (index: number) => [...store.keys()][index] ?? null,
}

Object.defineProperty(globalThis, 'localStorage', {
  value: localStorageMock,
  writable: true,
  configurable: true,
})

// Nothing has a size here, and long lists draw only what fits: everything
// that asks for its size is as large as a screen
globalThis.ResizeObserver = class implements ResizeObserver {
  private seen = new Set<Element>()

  constructor(private readonly tell: ConstructorParameters<typeof ResizeObserver>[0]) {}

  observe(target: Element) {
    this.seen.add(target)
    queueMicrotask(() => {
      if (!this.seen.has(target)) return
      const contentRect = new DOMRect(0, 0, 1280, 800)
      const size = [{ inlineSize: 1280, blockSize: 800 }]
      this.tell(
        [{ target, contentRect, borderBoxSize: size, contentBoxSize: size, devicePixelContentBoxSize: size }],
        this
      )
    })
  }

  unobserve(target: Element) {
    this.seen.delete(target)
  }

  disconnect() {
    this.seen.clear()
  }
}

// What fits does not scroll
Object.defineProperty(Element.prototype, 'scrollTop', { get: () => 0, set: () => {}, configurable: true })
