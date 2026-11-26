export function createConversationLoader<T>(options: {
  read: () => Promise<string>
  generation: () => number
  disposed: () => boolean
  loading: () => void
  apply: (rows: T[]) => void
  failed: (error: unknown) => void
  cancelled: () => void
}) {
  let request = 0
  return async (sourceGeneration?: number) => {
    const current = ++request
    options.loading()
    try {
      const raw = await options.read()
      if (options.disposed() || current !== request) return
      if (sourceGeneration !== undefined && sourceGeneration !== options.generation()) {
        options.cancelled()
        return
      }
      options.apply(JSON.parse(raw) as T[])
    } catch (error) {
      if (options.disposed() || current !== request) return
      if (sourceGeneration !== undefined && sourceGeneration !== options.generation()) {
        options.cancelled()
        return
      }
      options.failed(error)
    }
  }
}

