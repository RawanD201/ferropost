<template>
	<modal
		:title="$t('domain.ssl.titleWithDomain', { domain: domainName })"
		:width="780"
		:footer="false">
		<dl v-if="certInfo.endtime > 0" class="facts">
			<dt>{{ $t('domain.ssl.cert.status') }}</dt>
			<dd :class="daysLeft < 0 ? 'text-error' : 'text-success'">
				{{
					daysLeft < 0
						? $t('domain.ssl.expired')
						: $t('domain.ssl.validUntil', {
								date: formatTime(certInfo.endtime, 'yyyy-MM-dd'),
								days: daysLeft,
							})
				}}
			</dd>
			<dt>{{ $t('domain.ssl.cert.brand') }}</dt>
			<dd>{{ certInfo.issuer || '–' }}</dd>
			<dt>{{ $t('domain.ssl.cert.domains') }}</dt>
			<dd class="font-mono text-12px">{{ certInfo.dns?.join(', ') || '–' }}</dd>
		</dl>

		<section class="part">
			<div>
				<h3 class="part-title">{{ $t('domain.ssl.free.title') }}</h3>
				<p class="part-help">{{ $t('domain.ssl.free.help') }}</p>
			</div>
			<n-button type="primary" :loading="applying" @click="applyCertificate">
				{{ $t('domain.ssl.actions.applyFree') }}
			</n-button>
		</section>

		<section class="own">
			<h3 class="part-title">{{ $t('domain.ssl.own.title') }}</h3>
			<p class="part-help">{{ $t('domain.ssl.own.help') }}</p>
			<div class="cert-content">
				<div>
					<label class="field-label" for="ssl-key">{{ $t('domain.ssl.cert.privateKey') }}</label>
					<n-input
						v-model:value="certInfo.key_pem"
						class="pem"
						type="textarea"
						placeholder="-----BEGIN PRIVATE KEY-----"
						:rows="9"
						:input-props="{ id: 'ssl-key', spellcheck: false }">
					</n-input>
				</div>
				<div>
					<label class="field-label" for="ssl-cert">{{ $t('domain.ssl.cert.certificate') }}</label>
					<n-input
						v-model:value="certInfo.cert_pem"
						class="pem"
						type="textarea"
						placeholder="-----BEGIN CERTIFICATE-----"
						:rows="9"
						:input-props="{ id: 'ssl-cert', spellcheck: false }">
					</n-input>
				</div>
			</div>
			<div class="flex justify-end">
				<n-button
					:disabled="!certInfo.key_pem.trim() || !certInfo.cert_pem.trim()"
					:loading="saving"
					@click="saveCertificate">
					{{ $t('domain.ssl.actions.save') }}
				</n-button>
			</div>
		</section>
	</modal>
</template>

<script lang="ts" setup>
import { formatTime, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { applyCert, getSsl, setSsl } from '@/api/modules/domain'
import { certDaysLeft } from '../certificate'
import type { DomainCertInfo, MailDomain } from '../interface'

const emptyCert = (): DomainCertInfo => ({
	subject: '',
	issuer: '',
	not_before: '',
	not_after: '',
	dns: [],
	endtime: 0,
	key_pem: '',
	cert_pem: '',
})

const domainName = ref('')

const certInfo = ref(emptyCert())

const daysLeft = computed(() => certDaysLeft(certInfo.value.endtime))

const applying = ref(false)

const saving = ref(false)

const reload = async () => {
	const res = await getSsl({ domain: domainName.value })
	if (isObject<DomainCertInfo>(res)) {
		certInfo.value = { ...emptyCert(), ...res }
	}
	modalApi.getState<{ refresh: () => void }>().refresh()
}

const saveCertificate = async () => {
	saving.value = true
	try {
		await setSsl({
			domain: domainName.value,
			key: certInfo.value.key_pem,
			certificate: certInfo.value.cert_pem,
		})
		await reload()
	} finally {
		saving.value = false
	}
}

const applyCertificate = async () => {
	applying.value = true
	try {
		await applyCert({ domain: domainName.value })
		await reload()
	} finally {
		applying.value = false
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { row } = modalApi.getState<{ row: MailDomain }>()
		domainName.value = row.domain
		// A copy: typing here must not change the list
		certInfo.value = { ...emptyCert(), ...row.cert_info }
	},
})
</script>

<style lang="scss" scoped>
.facts {
	display: grid;
	grid-template-columns: 120px 1fr;
	gap: 8px 16px;
	margin: 0;
	padding: 4px 0 16px;

	dt {
		color: var(--color-text-3);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
}

.part,
.own {
	padding: 16px 0;
	border-top: 1px solid var(--color-border-1);
}

.part {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 32px;
}

.own {
	padding-bottom: 0;
}

.part-title {
	margin: 0;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);
}

.part-help {
	margin: 4px 0 0;
	color: var(--color-text-2);
}

.cert-content {
	display: grid;
	grid-template-columns: 1fr 1fr;
	gap: 16px;
	margin: 16px 0;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
	}
}

.field-label {
	display: block;
	margin-bottom: 6px;
	font-weight: 500;
	color: var(--color-text-1);
}

.pem {
	font-family: var(--font-mono);
	font-size: 12px;
}
</style>
