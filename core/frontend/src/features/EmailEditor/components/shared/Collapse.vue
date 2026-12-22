<template>
	<n-collapse arrow-placement="right" display-directive="show">
		<slot></slot>
	</n-collapse>
</template>

<style lang="scss" scoped>
.n-collapse {
	--n-title-padding: 0 !important;
	--n-item-margin: 0 !important;
	--n-title-font-weight: 600 !important;

	:deep(.n-collapse-item) {
		> .n-collapse-item__header .n-collapse-item__header-main {
			justify-content: space-between;
			padding: 12px 16px;
		}

		.n-collapse-item__content-inner {
			padding: 0 16px 16px;
		}
	}
}
</style>
