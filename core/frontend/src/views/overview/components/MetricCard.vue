<template>
	<component :is="clickable ? 'button' : 'div'" class="metric" :class="{ clickable }">
		<div class="title">{{ title }}</div>
		<div class="value" :class="{ warning }">
			{{ value }}<span v-if="unit" class="unit">{{ unit }}</span>
			<span v-if="count !== undefined" class="count">{{ formatCount(count) }}</span>
			<i v-if="clickable" class="i-lucide-arrow-up-right arrow"></i>
		</div>
	</component>
</template>

<script setup lang="ts">
defineProps({
	title: {
		type: String,
		default: '',
	},
	value: {
		type: Number,
		default: 0,
	},
	/** How many mails the rate stands for */
	count: {
		type: Number,
		default: undefined,
	},
	unit: {
		type: String,
		default: '',
	},
	warning: {
		type: Boolean,
		default: false,
	},
	clickable: {
		type: Boolean,
		default: false,
	},
})

const formatCount = (count: number) => count.toLocaleString()
</script>

<style lang="scss" scoped>
.metric {
	display: flex;
	flex-direction: column;
	padding: 18px 20px 20px;
	border: none;
	background: none;
	color: inherit;
	font: inherit;
	text-align: left;
	// Rules to the right and below, also when the strip wraps; its edge hides the last ones
	box-shadow:
		1px 0 0 var(--color-border-1),
		0 1px 0 var(--color-border-1);

	&.clickable {
		cursor: pointer;

		&:hover {
			background: var(--color-bg-3);
		}

		&:focus-visible {
			outline-offset: -2px;
		}
	}
}

.title {
	margin-bottom: 6px;
	color: var(--color-text-2);
}

.value {
	display: flex;
	align-items: baseline;
	font-size: 30px;
	line-height: 36px;
	font-weight: 500;
	letter-spacing: -0.02em;

	&.warning {
		color: var(--color-warning-1);
	}
}

.unit {
	margin-left: 3px;
	font-size: 16px;
	color: var(--color-text-3);
}

.count {
	margin-left: auto;
	font-size: 14px;
	font-weight: 400;
	letter-spacing: 0;
	color: var(--color-text-3);
}

.arrow {
	align-self: center;
	margin-left: auto;
	font-size: 16px;
	color: var(--color-text-3);
}
</style>
