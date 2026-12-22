<template>
	<div>
		<edit-section
			:title="$t('domain.edit.domainConfiguration.serverTitle')"
			:text="$t('domain.edit.domainConfiguration.serverHelp')">
			<n-form>
				<n-form-item :label="$t('domain.form.hostname')">
					<n-input
						v-model:value="hostname"
						:placeholder="`mail.${domain}`"
						:input-props="{ spellcheck: false }">
					</n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.domainConfiguration.dedicatedIp')">
					<div class="flex-1">
						<div class="flex gap-12px">
							<n-input
								v-model:value="domainIp"
								:placeholder="$t('domain.edit.domainConfiguration.notSet')">
							</n-input>
							<n-button @click="testConnection">
								{{ $t('domain.edit.domainConfiguration.testConnection') }}
							</n-button>
						</div>
						<p class="help">{{ $t('domain.edit.domainConfiguration.dedicatedIpDesc') }}</p>
					</div>
				</n-form-item>
			</n-form>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.domainConfiguration.limitsTitle')"
			:text="$t('domain.edit.domainConfiguration.limitsHelp')">
			<n-form>
				<div class="grid grid-cols-2 gap-16px">
					<n-form-item :label="$t('domain.edit.domainConfiguration.domainQuota')">
						<quota-input v-model:value="quota"></quota-input>
					</n-form-item>
					<n-form-item :label="$t('domain.edit.domainConfiguration.mailboxCount')">
						<n-input-number v-model:value="mailboxes" class="flex-1" :min="1" :show-button="false">
						</n-input-number>
					</n-form-item>
				</div>
				<n-form-item :show-label="false">
					<div class="flex-1">
						<n-checkbox v-model:checked="sendOnly">{{ $t('domain.form.sendOnly') }}</n-checkbox>
						<p class="help">{{ $t('domain.form.sendOnlyHelp') }}</p>
					</div>
				</n-form-item>
				<n-form-item v-if="!sendOnly" :label="$t('domain.edit.domainConfiguration.catchAll')">
					<div class="flex-1">
						<n-input
							v-model:value="catch_email"
							:placeholder="$t('domain.edit.domainConfiguration.notSet')">
						</n-input>
						<p class="help">{{ $t('domain.edit.domainConfiguration.catchAllDesc') }}</p>
					</div>
				</n-form-item>
			</n-form>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.domainConfiguration.brandInfo')"
			:text="$t('domain.edit.domainConfiguration.aiDescription')">
			<template v-if="createdBrandInfo">
				<label class="flex items-center gap-12px mb-16px">
					<n-switch v-model:value="brandInfo" @update:value="switchBrandInfo"></n-switch>
					<span class="text-basic">{{ $t('domain.edit.domainConfiguration.useBrand') }}</span>
				</label>
				<n-form-item
					:label="$t('domain.edit.domainConfiguration.specifyDomain')"
					:show-feedback="false">
					<div class="flex-1">
						<div v-for="url in urls" :key="url" class="font-mono text-12px leading-20px">
							{{ url }}
						</div>
					</div>
				</n-form-item>
			</template>
			<template v-else>
				<n-alert v-if="!supplierStatus" class="mb-16px" type="warning" :show-icon="false">
					<div class="flex items-center justify-between gap-16px">
						<span>{{ $t('domain.edit.domainConfiguration.aiIntegrationWarning') }}</span>
						<n-button size="small" @click="jumpToAiSettings">
							{{ $t('domain.edit.domainConfiguration.integrateImmediately') }}
						</n-button>
					</div>
				</n-alert>
				<n-form-item :label="$t('domain.edit.domainConfiguration.specifyDomain')">
					<div class="flex flex-1 gap-12px">
						<n-input
							v-model:value="urls[0]"
							:placeholder="$t('domain.form.urlsPlacement')"
							:disabled="!supplierStatus">
						</n-input>
						<n-button :disabled="!supplierStatus" @click="handleCreateBrand">
							{{ $t('domain.edit.domainConfiguration.createNow') }}
						</n-button>
					</div>
				</n-form-item>
			</template>
		</edit-section>

		<WaitAndCheckDomainStatus ref="waitRef" />
	</div>
</template>

<script setup lang="ts">
import { checkAiConfiguration } from '@/api/modules/domain'
import QuotaInput from '@/views/domain/components/QuotaInput.vue'
import WaitAndCheckDomainStatus from '@/views/domain/components/WaitAndCheckDomainStatus.vue'
import {
	createBrandInfo,
	switchBrandInfo,
	testConnection,
} from '../controller/domainConfiguration.controller'
import { getEditDomainStoreData } from '../store'

import EditSection from './EditSection.vue'

const router = useRouter()

const route = useRoute()

const domain = route.params.domain as string

const {
	domainIp,
	hostname,
	quota,
	mailboxes,
	catch_email,
	sendOnly,
	urls,
	brandInfo,
	createdBrandInfo,
} = getEditDomainStoreData()

const waitRef = ref<InstanceType<typeof WaitAndCheckDomainStatus>>()

// Whether an AI model is set up
const supplierStatus = ref(false)

const checkAiConfig = async () => {
	const res = (await checkAiConfiguration()) as { is_configured?: boolean } | undefined
	supplierStatus.value = !!res?.is_configured
}

checkAiConfig()

const handleCreateBrand = () => {
	createBrandInfo((name, callback) => waitRef.value?.open(name, callback))
}

const jumpToAiSettings = () => {
	router.push({ name: 'AiModel' })
}
</script>

<style scoped lang="scss">
.help {
	margin: 6px 0 0;
	font-size: 12px;
	line-height: 18px;
	color: var(--color-text-3);
}
</style>
