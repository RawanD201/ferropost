<template>
	<div class="edit-domain">
		<router-link to="/domain" class="back">
			<i class="i-lucide-arrow-left"></i>
			{{ $t('domain.edit.breadcrumb.back') }}
		</router-link>
		<div class="bt-title mb-4px!">{{ domain }}</div>
		<n-tabs v-model:value="activeTab" type="line" class="edit-tabs">
			<n-tab
				v-for="tab in tabs"
				:key="tab.name"
				:name="tab.name"
				:disabled="tab.name !== 'domain' && !createdBrandInfo"
				:title="
					tab.name !== 'domain' && !createdBrandInfo ? $t('domain.edit.common.noBrandInfo') : ''
				">
				{{ tab.label }}
			</n-tab>
		</n-tabs>

		<n-spin :show="!loaded" class="min-h-200px">
			<component :is="current.component" :class="{ invisible: !loaded }" />
		</n-spin>

		<div v-if="current.save" class="save-bar">
			<n-button type="primary" :loading="saving" :disabled="!loaded" @click="handleSave">
				{{ $t('domain.edit.save') }}
			</n-button>
		</div>
	</div>
</template>

<script setup lang="ts">
import type { Component, Ref } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import {
	getDomainDetail,
	updateDomain,
	resetAllApiStatus,
} from './controller/domainConfiguration.controller'
import { updateProjectDetail } from './controller/projectDetail.controller'
import { updateCompanyProfile } from './controller/companyProfile.controller'
import { updateStylingInfo } from './controller/styling.controller'
import { updateFooterSettingsInfo } from './controller/footerSettings.controller'
import { getEditDomainStoreData } from './store'

import DomainConfiguration from './components/DomainConfiguration.vue'
import ProjectDetails from './components/ProjectDetails.vue'
import CompanyProfile from './components/CompanyProfile.vue'
import Styling from './components/Styling.vue'
import Sitemap from './components/Sitemap.vue'
import FooterSettings from './components/FooterSettings.vue'

interface Tab {
	name: string
	label: string
	component: Component
	/** Set once the server's values have arrived. Saving before that would clear them. */
	loaded: Ref<boolean>
	/** Absent when the tab saves its rows one by one */
	save?: () => Promise<void>
}

const { t } = useI18n()

const route = useRoute()

const domain = route.params.domain as string

const store = getEditDomainStoreData()

const { createdBrandInfo } = store

const tabs: Tab[] = [
	{
		name: 'domain',
		label: t('domain.edit.tabs.domainConfiguration'),
		component: DomainConfiguration,
		loaded: store.hasGotDomainConfiguration,
		save: updateDomain,
	},
	{
		name: 'project',
		label: t('domain.edit.tabs.projectDetails'),
		component: ProjectDetails,
		loaded: store.hasGotProjectDetail,
		save: () => updateProjectDetail(domain),
	},
	{
		name: 'company',
		label: t('domain.edit.tabs.companyProfile'),
		component: CompanyProfile,
		loaded: store.hasGotCompanyProfile,
		save: () => updateCompanyProfile(domain),
	},
	{
		name: 'styling',
		label: t('domain.edit.tabs.styling'),
		component: Styling,
		loaded: store.hasGotStyling,
		save: () => updateStylingInfo(domain),
	},
	{
		name: 'sitemap',
		label: t('domain.edit.tabs.sitemap'),
		component: Sitemap,
		loaded: store.hasGotSitemap,
	},
	{
		name: 'footer',
		label: t('domain.edit.tabs.footerSettings'),
		component: FooterSettings,
		loaded: store.hasGotFootersettings,
		save: () => updateFooterSettingsInfo(domain),
	},
]

const activeTab = ref('domain')

const current = computed(() => tabs.find(tab => tab.name === activeTab.value) ?? tabs[0])

const loaded = computed(() => current.value.loaded.value)

const saving = ref(false)

const handleSave = async () => {
	saving.value = true
	try {
		await current.value.save?.()
	} finally {
		saving.value = false
	}
}

// What the last visit left behind belongs to another domain
createdBrandInfo.value = false
resetAllApiStatus()
getDomainDetail(domain)

onBeforeRouteLeave(resetAllApiStatus)
</script>

<style scoped lang="scss">
.edit-domain {
	padding: 24px 24px 0;

	@media (max-width: 760px) {
		padding: 16px 16px 0;
	}
}

.back {
	display: inline-flex;
	align-items: center;
	gap: 6px;
	margin-bottom: 8px;
	color: var(--color-text-2);

	&:hover {
		color: var(--color-primary-1);
	}
}

.edit-tabs {
	--n-tab-gap: 28px;
	--n-tab-padding: 10px 0 12px;
	--n-tab-border-color: var(--color-border-1);
}

// Stays in view under a long form
.save-bar {
	position: sticky;
	bottom: 0;
	z-index: 1;
	padding: 16px 0 16px 316px;
	background: var(--color-bg-2);
	border-top: 1px solid var(--color-border-1);

	@media (max-width: 760px) {
		padding: 12px 0;
	}
}
</style>
