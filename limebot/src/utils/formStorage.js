export function loadDraft(key, fallback) {
  if (typeof window === 'undefined') {
    return structuredClone(fallback)
  }

  try {
    const raw = window.localStorage.getItem(key)
    if (!raw) {
      return structuredClone(fallback)
    }

    return {
      ...structuredClone(fallback),
      ...JSON.parse(raw),
    }
  } catch {
    return structuredClone(fallback)
  }
}

export function saveDraft(key, payload) {
  if (typeof window === 'undefined') {
    return
  }

  window.localStorage.setItem(key, JSON.stringify(payload))
}

export function clearDraft(key) {
  if (typeof window === 'undefined') {
    return
  }

  window.localStorage.removeItem(key)
}
