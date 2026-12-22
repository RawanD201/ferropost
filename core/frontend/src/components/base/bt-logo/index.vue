<template>
	<svg :width="size" :height="size" viewBox="0 0 40 40" role="img" aria-label="Ferropost">
		<path class="stamp" :d="stamp" />
		<path class="letter" d="M12 10h17.5l-3 5H17.5v4h9.5l-3 5h-6.500v7H12z" />
	</svg>
</template>

<script lang="ts" setup>
defineProps({
	size: {
		type: Number,
		default: 32,
	},
})

// A postage stamp: a square whose edges are perforated by half circles
const holes = 5
const radius = 2
const start = 2
const gap = (36 - holes * radius * 2) / (holes + 1)

const edge = (axis: 'h' | 'v', sign: 1 | -1) => {
	const hole = axis === 'h' ? `${sign * radius * 2} 0` : `0 ${sign * radius * 2}`
	const step = `${axis}${sign * gap}`
	return `${`${step}a${radius} ${radius} 0 0 0 ${hole}`.repeat(holes)}${step}`
}

const stamp = `M${start} ${start}${edge('h', 1)}${edge('v', 1)}${edge('h', -1)}${edge('v', -1)}z`
</script>

<style lang="scss" scoped>
.stamp {
	fill: var(--color-brand-1);
}

.letter {
	fill: #fff;
}
</style>
