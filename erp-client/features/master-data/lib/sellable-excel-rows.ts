export function sellableSupplierLabel(supplierCount: number): string {
    return supplierCount <= 1 ? "单一供应商" : `${supplierCount} 家可供`
}

export async function mapWithConcurrency<T, R>(
    items: readonly T[],
    limit: number,
    mapper: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
    if (items.length === 0) return []
    const results: R[] = Array.from({ length: items.length })
    let next = 0
    const workerCount = Math.max(1, Math.min(limit, items.length))
    await Promise.all(
        Array.from({ length: workerCount }, async () => {
            while (next < items.length) {
                const index = next
                next += 1
                results[index] = await mapper(items[index]!, index)
            }
        }),
    )
    return results
}
