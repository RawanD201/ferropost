<template>
	<div>
		<edit-section
			:title="$t('domain.edit.companyProfile.title')"
			:text="$t('domain.edit.companyProfile.help')">
			<n-form>
				<n-form-item :label="$t('domain.edit.companyProfile.legalCompanyName')">
					<n-input v-model:value="legal_company_name" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.companyProfile.website')">
					<n-input v-model:value="web_site" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.companyProfile.additionalInfo')">
					<n-input
						v-model:value="company_profile"
						type="textarea"
						:rows="6"
						placeholder=""></n-input>
				</n-form-item>
			</n-form>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.companyProfile.contactInfo')"
			:text="$t('domain.edit.companyProfile.contactHelp')">
			<n-form>
				<n-form-item :label="$t('domain.edit.companyProfile.contactEmail')">
					<n-input v-model:value="email" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.companyProfile.phoneNumber')">
					<n-input v-model:value="phone" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.companyProfile.supportUrl')">
					<n-input v-model:value="support_url" placeholder=""></n-input>
				</n-form-item>
			</n-form>
		</edit-section>
	</div>
</template>

<script setup lang="ts">
import { getCompanyProfile } from '../controller/companyProfile.controller'
import { getEditDomainStoreData } from '../store'

import EditSection from './EditSection.vue'

const { legal_company_name, web_site, phone, company_profile, email, support_url } =
	getEditDomainStoreData()

const route = useRoute()

getCompanyProfile(route.params.domain as string)
</script>
