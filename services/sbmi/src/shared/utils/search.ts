import { computed, ref, type ComputedRef, type Ref } from 'vue'

/** Lower case without accents, so "émile" and "Emile" match */
function normalize(text: string): string {
  return text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase()
}

/**
 * Whether any of the fields contains the query (case and accent insensitive).
 * An empty query matches everything.
 */
export function matchesSearch(query: string, ...fields: string[]): boolean {
  const needle = normalize(query.trim())
  return needle === '' || fields.some((field) => normalize(field).includes(needle))
}

/**
 * Search state for a list, used together with SearchInput.vue:
 *
 *   const { query, results } = useSearch(() => users.list, (user) => [user.name, user.email])
 *   <SearchInput v-model="query" placeholder="Search user..." />
 *
 * @param items The list to search (a getter, so changes of the list are picked up)
 * @param fields The texts of an item the query is matched against
 * @returns query: the search text (v-model of SearchInput), results: the matching items in list order
 */
export function useSearch<T>(
  items: () => readonly T[],
  fields: (item: T) => string[],
): { query: Ref<string>; results: ComputedRef<T[]> } {
  const query = ref('')
  const results = computed(() => items().filter((item) => matchesSearch(query.value, ...fields(item))))
  return { query, results }
}
