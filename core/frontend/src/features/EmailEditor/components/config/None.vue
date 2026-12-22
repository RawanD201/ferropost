<template>
	<div class="none">
		<i class="i-lucide-mouse-pointer-click icon"></i>
		<div class="title">{{ $t('template.editor.tabs.none') }}</div>
		<div>{{ $t('template.editor.tabs.noneHint') }}</div>
	</div>
</template>

<style lang="scss" scoped>
.none {
	display: flex;
	flex-direction: column;
	align-items: center;
	gap: 4px;
	padding: 72px 32px;
	color: var(--color-text-3);
	text-align: center;
}

.icon {
	margin-bottom: 8px;
	font-size: 24px;
}

.title {
	font-weight: 500;
	color: var(--color-text-1);
}
</style>
