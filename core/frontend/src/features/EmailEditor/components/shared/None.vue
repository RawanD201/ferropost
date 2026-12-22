<template>
	<div class="block-none">
		<slot></slot>
	</div>
</template>

<style lang="scss" scoped>
// Drawn on the mail, which is white in both themes
.block-none {
	display: flex;
	align-items: center;
	justify-content: center;
	height: 96px;
	border: 1px dashed #c6ccd7;
	background-color: #f8f9fb;
	color: #505a6b;
	font-size: 13px;
}
</style>
