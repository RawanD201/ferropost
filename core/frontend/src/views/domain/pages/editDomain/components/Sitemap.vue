<template>
	<edit-section :title="$t('domain.edit.sitemap.title')" :text="$t('domain.edit.sitemap.help')">
		<p v-if="sitemap.length === 0" class="mb-12px text-desc">
			{{ $t('domain.edit.sitemap.empty') }}
		</p>
		<div v-for="(item, index) in sitemap" :key="index" class="link-row">
			<n-input
				v-model:value="item.title"
				:placeholder="$t('domain.edit.sitemap.linkTitle')"
				:input-props="{ 'aria-label': $t('domain.edit.sitemap.linkTitle') }">
			</n-input>
			<n-input
				v-model:value="item.uri_path"
				placeholder="/pricing"
				:input-props="{ 'aria-label': $t('domain.edit.sitemap.linkPath'), spellcheck: false }">
			</n-input>
			<n-button :disabled="!item.title || !item.uri_path" @click="handleSave(item)">
				{{ $t('common.actions.save') }}
			</n-button>
			<n-button
				quaternary
				class="icon-button"
				:aria-label="$t('common.actions.delete')"
				:title="$t('common.actions.delete')"
				@click="handleRemove(item)">
				<i class="i-lucide-trash-2"></i>
			</n-button>
		</div>
		<n-button @click="handleAdd">{{ $t('domain.edit.sitemap.addLink') }}</n-button>
	</edit-section>
</template>

<script setup lang="ts">
import {
	getSitemapInfo,
	saveSitemapLink,
	removeSitemapLink,
} from '../controller/sitemap.controller'
import { getEditDomainStoreData } from '../store'
import { SiteInfo } from '../dto'

import EditSection from './EditSection.vue'

const { sitemap } = getEditDomainStoreData()

const route = useRoute()

const domain = route.params.domain as string

getSitemapInfo(domain)

const handleSave = async (link: SiteInfo) => {
	await saveSitemapLink(domain, link)
}

const handleRemove = async (link: SiteInfo) => {
	if (link.savedPath) {
		await removeSitemapLink(domain, link.savedPath)
	}
	sitemap.value = sitemap.value.filter(item => item !== link)
}

const handleAdd = () => {
	sitemap.value.push({ title: '', uri_path: '' })
}
</script>

<style scoped lang="scss">
.link-row {
	display: grid;
	grid-template-columns: 1fr 1.4fr auto auto;
	gap: 8px;
	margin-bottom: 8px;
}

.icon-button {
	--n-padding: 0 9px !important;
	font-size: 15px;
}
</style>
