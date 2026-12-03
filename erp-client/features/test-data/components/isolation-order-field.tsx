import { BusinessFailureState } from "@/components/business"
import { FieldFrame, useFieldA11y } from "@/components/form"
import { MultiOptionCombobox } from "@/components/ui/multi-option-combobox"
import type { ComboboxOption } from "@/components/ui/option-combobox"
import { useSearchInput } from "@/features/entity-selectors/hooks/use-search-input"
import { useIsolationSalesOrders } from "@/features/test-data/hooks/queries"
import { getErrorMessage, isPermissionDeniedError } from "@/lib/api/errors"

export const MAX_ISOLATION_ORDERS = 20

export type IsolationOrderOption = ComboboxOption & { orderNumber: string }

export function IsolationOrderField({ disabled }: { disabled: boolean }) {
    const id = "test-data-isolation-orders"
    const search = useSearchInput()
    const orders = useIsolationSalesOrders(search.input)
    const description = `每批最多选择 ${MAX_ISOLATION_ORDERS} 张销售单。`
    const { field, isInvalid, errors, descriptionId, errorId, describedBy } =
        useFieldA11y<IsolationOrderOption[]>(description, id)
    const selected = field.state.value
    const selectedById = new Map(
        selected.map((option) => [option.value, option]),
    )
    const candidates = new Map<string, IsolationOrderOption>()

    if (isPermissionDeniedError(orders.error)) {
        return (
            <BusinessFailureState
                error={orders.error}
                idPrefix={`${id}-load`}
            />
        )
    }

    for (const page of orders.isError ? [] : (orders.data?.pages ?? [])) {
        for (const order of page.items) {
            candidates.set(order.id, {
                value: order.id,
                orderNumber: order.documentNumber,
                label: `${order.documentNumber} · ${order.customerName}`,
                disabled:
                    selected.length >= MAX_ISOLATION_ORDERS &&
                    !selectedById.has(order.id),
            })
        }
    }

    return (
        <FieldFrame
            label="销售单"
            htmlFor={id}
            required
            description={description}
            descriptionId={descriptionId}
            isInvalid={isInvalid}
            disabled={disabled}
            errors={errors}
            errorId={errorId}
        >
            <MultiOptionCombobox
                id={id}
                name={field.name}
                options={[...candidates.values()]}
                selectedOptions={selected}
                value={selected.map((option) => option.value)}
                onValueChange={(ids) =>
                    field.handleChange(
                        ids.flatMap((key) => {
                            const option =
                                candidates.get(key) ?? selectedById.get(key)
                            return option ? [option] : []
                        }),
                    )
                }
                onBlur={field.handleBlur}
                getChipLabel={(option) =>
                    selectedById.get(option.value)?.orderNumber ?? option.label
                }
                filterMode="remote"
                onSearchChange={search.onSearchChange}
                loading={orders.isFetching}
                disabled={disabled}
                required
                aria-invalid={isInvalid || undefined}
                aria-describedby={describedBy}
                placeholder="选择销售单，或搜索单号、客户名称"
                emptyLabel={
                    orders.isError
                        ? getErrorMessage(
                              orders.error,
                              "销售单加载失败，请重试",
                          )
                        : "没有符合条件的销售单"
                }
                onRefresh={() => orders.refetch({ throwOnError: true })}
                hasMore={orders.hasNextPage && !orders.isError}
                onLoadMore={() => void orders.fetchNextPage()}
                loadMoreId={`${id}-more`}
            />
        </FieldFrame>
    )
}
