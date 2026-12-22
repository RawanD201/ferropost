<template>
	<div class="row-actions">
		<n-button
			v-for="action in inline"
			:key="action.key"
			text
			:type="action.danger ? 'error' : 'primary'"
			:disabled="action.disabled"
			@click="action.onClick()">
			{{ action.label }}
		</n-button>
		<n-dropdown v-if="menu.length > 0" trigger="click" placement="bottom-end" :options="menu" @select="handleSelect">
			<n-button text class="more" :aria-label="$t('common.actions.more')" :title="$t('common.actions.more')">
				<i class="i-lucide-ellipsis"></i>
			</n-button>
		</n-dropdown>
	</div>
</template>

<script lang="ts" setup>
import type { DropdownOption } from 'naive-ui'

export interface RowAction {
	key: string
	label: string
	/** Deletes or stops something: shown in red */
	danger?: boolean
	disabled?: boolean
	onClick: () => unknown
}

const props = withDefaults(
	defineProps<{
		actions: RowAction[]
		/** How many actions stay visible; the others go into a menu */
		visible?: number
	}>(),
	{ visible: 2 }
)

const fits = computed(() => props.actions.length <= props.visible)

const inline = computed(() => (fits.value ? props.actions : props.actions.slice(0, props.visible)))

const menu = computed<DropdownOption[]>(() =>
	fits.value
		? []
		: props.actions.slice(props.visible).map(action => ({
				key: action.key,
				label: action.label,
				disabled: action.disabled,
				props: action.danger ? { style: 'color: var(--color-error-1)' } : undefined,
			}))
)

const handleSelect = (key: string) => {
	props.actions.find(action => action.key === key)?.onClick()
}
</script>

<style lang="scss" scoped>
.row-actions {
	display: inline-flex;
	align-items: center;
	gap: 14px;
	white-space: nowrap;
}

.more {
	font-size: 17px;
}
</style>
