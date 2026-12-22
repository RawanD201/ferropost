<template>
	<div>
		<edit-section
			:title="$t('domain.edit.styling.colorPalette')"
			:text="$t('domain.edit.styling.colorHelp')">
			<n-form class="grid grid-cols-2 gap-x-16px">
				<n-form-item v-for="item in colors" :key="item.label" :label="item.label">
					<div class="flex gap-8px w-full">
						<n-color-picker
							v-model:value="item.value.value"
							class="w-44px! shrink-0"
							:show-alpha="false"
							:modes="['hex']"
							:render-label="() => ''">
						</n-color-picker>
						<n-input
							v-model:value="item.value.value"
							class="font-mono"
							placeholder="#1a2b3c"
							:input-props="{ 'aria-label': item.label, spellcheck: false }">
						</n-input>
					</div>
				</n-form-item>
			</n-form>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.styling.typography')"
			:text="$t('domain.edit.styling.fontHelp')">
			<n-form>
				<n-form-item v-for="item in fonts" :key="item.label" :label="item.label">
					<div class="flex-1">
						<n-input v-model:value="item.value.value" placeholder="Georgia, serif"></n-input>
						<div class="preview" :class="item.size" :style="{ fontFamily: item.value.value }">
							{{ $t('domain.edit.styling.previewText') }}
						</div>
					</div>
				</n-form-item>
			</n-form>
		</edit-section>
	</div>
</template>

<script setup lang="ts">
import { getStylingInfo } from '../controller/styling.controller'
import { getEditDomainStoreData } from '../store'

import EditSection from './EditSection.vue'

const { t } = useI18n()

const store = getEditDomainStoreData()

const colors = [
	{ label: t('domain.edit.styling.accentColor'), value: store.accent_color },
	{ label: t('domain.edit.styling.textColor'), value: store.text_color },
	{ label: t('domain.edit.styling.pageBackground'), value: store.page_background },
	{ label: t('domain.edit.styling.containerBackground'), value: store.container_background },
	{ label: t('domain.edit.styling.linkFooterColor'), value: store.link_footer_color },
	{ label: t('domain.edit.styling.linkSocialColor'), value: store.link_social_color },
]

const fonts = [
	{ label: t('domain.edit.styling.headingFont'), value: store.heading_font, size: 'heading' },
	{ label: t('domain.edit.styling.bodyFont'), value: store.body_font, size: 'body' },
]

const route = useRoute()

getStylingInfo(route.params.domain as string)
</script>

<style scoped lang="scss">
.preview {
	margin-top: 10px;
	color: var(--color-text-1);

	&.heading {
		font-size: 22px;
		line-height: 28px;
	}

	&.body {
		font-size: 14px;
		line-height: 20px;
	}
}
</style>
