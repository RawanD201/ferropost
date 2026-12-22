<template>
	<container :label="$t('template.editor.fields.border')">
		<template #value>
			<span class="text-12px text-desc">{{ $t('template.editor.fields.eachSide') }}</span>
			<n-switch v-model:value="config.more" size="small" @update:value="onUpdateMore"></n-switch>
		</template>
		<template #options>
			<more-options :show="config.more">
				<template #all>
					<base-border v-model:value="config.all" />
				</template>
				<template #top>
					<base-border v-model:value="config.top" />
				</template>
				<template #left>
					<base-border v-model:value="config.left" />
				</template>
				<template #right>
					<base-border v-model:value="config.right" />
				</template>
				<template #bottom>
					<base-border v-model:value="config.bottom" />
				</template>
			</more-options>
		</template>
	</container>
</template>

<script lang="ts" setup>
import { BorderStyle, MoreStyle } from '../../types/base'

import Container from './BaseContainer.vue'
import MoreOptions from './MoreOptions.vue'
import BaseBorder from './BaseBorder.vue'

const config = defineModel<MoreStyle<BorderStyle>>('value', {
	default: () => ({
		more: false,
		all: {
			width: '0',
			style: 'solid',
			color: '',
		},
		top: {
			width: '0',
			style: 'solid',
			color: '',
		},
		left: {
			width: '0',
			style: 'solid',
			color: '',
		},
		right: {
			width: '0',
			style: 'solid',
			color: '',
		},
		bottom: {
			width: '0',
			style: 'solid',
			color: '',
		},
	}),
})

const onUpdateMore = (val: boolean) => {
	// Copies: the sides must not share one object
	const { all, top } = config.value
	if (val) {
		config.value.top = { ...all }
		config.value.right = { ...all }
		config.value.bottom = { ...all }
		config.value.left = { ...all }
	} else {
		config.value.all = { ...top }
	}
}
</script>
