<template>
	<edit-section
		:title="$t('domain.edit.footerSettings.title')"
		:text="$t('domain.edit.footerSettings.help')">
		<n-form>
			<n-form-item :label="$t('domain.edit.footerSettings.copyrightText')" required>
				<n-input v-model:value="copyright_text" placeholder=""></n-input>
			</n-form-item>
			<n-form-item :label="$t('domain.edit.footerSettings.disclaimer')" required>
				<n-input v-model:value="disclaimer" type="textarea" :rows="5" placeholder=""></n-input>
			</n-form-item>
		</n-form>
	</edit-section>
</template>

<script setup lang="ts">
import { getFootersettingsInfo } from '../controller/footerSettings.controller'
import { getEditDomainStoreData } from '../store'

import EditSection from './EditSection.vue'

const { copyright_text, disclaimer } = getEditDomainStoreData()

const route = useRoute()

getFootersettingsInfo(route.params.domain as string)
</script>
