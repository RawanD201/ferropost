<template>
	<setting-row :title="t('settings.common.twoStep.title')" :help="t('settings.common.twoStep.help')">
		<n-skeleton v-if="status === null" text class="w-160px"></n-skeleton>

		<!-- Shown once, before anything else -->
		<div v-else-if="recoveryCodes.length" class="flex flex-col gap-12px">
			<n-alert type="warning" :show-icon="false">{{ t('settings.common.twoStep.recoveryOnce') }}</n-alert>
			<ul class="codes">
				<li v-for="item in recoveryCodes" :key="item">{{ item }}</li>
			</ul>
			<n-flex>
				<n-button @click="copyText(recoveryCodes.join('\n'))">{{ t('common.actions.copy') }}</n-button>
				<n-button type="primary" @click="recoveryCodes = []">
					{{ t('settings.common.twoStep.saved') }}
				</n-button>
			</n-flex>
		</div>

		<div v-else-if="step === 'idle'" class="flex items-center justify-between gap-16px">
			<div>
				<div class="flex items-center gap-8px">
					<i v-if="status.enabled" class="i-lucide-shield-check text-success"></i>
					{{ status.enabled ? t('settings.common.twoStep.on') : t('settings.common.twoStep.off') }}
				</div>
				<div v-if="status.enabled" class="hint">
					{{ t('settings.common.twoStep.recoveryLeft', { count: status.recovery_left }) }}
				</div>
			</div>
			<n-button @click="open(status.enabled ? 'disable' : 'password')">
				{{ status.enabled ? t('settings.common.twoStep.turnOff') : t('settings.common.twoStep.setUp') }}
			</n-button>
		</div>

		<form v-else class="flex flex-col gap-12px" @submit.prevent="handleSubmit">
			<template v-if="step === 'scan'">
				<p>{{ t('settings.common.twoStep.scan') }}</p>
				<img class="qr" :src="setup.qr" :alt="t('settings.common.twoStep.qr')" />
				<div>
					<div class="hint">{{ t('settings.common.twoStep.secret') }}</div>
					<n-flex align="center" :size="4" :wrap="false">
						<code class="secret">{{ setup.secret }}</code>
						<n-button
							quaternary
							size="small"
							:aria-label="t('common.actions.copy')"
							:title="t('common.actions.copy')"
							@click="copyText(setup.secret)">
							<i class="i-lucide-copy"></i>
						</n-button>
					</n-flex>
				</div>
			</template>
			<n-input
				v-else
				v-model:value="password"
				type="password"
				show-password-on="click"
				:placeholder="t('settings.common.twoStep.password')"
				:input-props="{
					autocomplete: 'current-password',
					'aria-label': t('settings.common.twoStep.password'),
				}">
			</n-input>
			<n-input
				v-if="step !== 'password'"
				v-model:value="code"
				:placeholder="codeLabel"
				:input-props="{ autocomplete: 'one-time-code', spellcheck: false, 'aria-label': codeLabel }">
			</n-input>
			<n-flex>
				<n-button
					attr-type="submit"
					:type="step === 'disable' ? 'error' : 'primary'"
					:disabled="!canSubmit"
					:loading="saving">
					{{ submitText }}
				</n-button>
				<n-button quaternary @click="open('idle')">{{ t('common.actions.cancel') }}</n-button>
			</n-flex>
		</form>
	</setting-row>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { useCopy } from '@/hooks/useCopy'
import {
	disableTwoStep,
	enableTwoStep,
	getTwoStepStatus,
	setupTwoStep,
	type TwoStepSetup,
	type TwoStepStatus,
} from '@/api/modules/settings/twoStep'
import SettingRow from './SettingRow.vue'

type Step = 'idle' | 'password' | 'scan' | 'disable'

const { t } = useI18n()

const { copyText } = useCopy()

const status = ref<TwoStepStatus | null>(null)

const step = ref<Step>('idle')

const password = ref('')

const code = ref('')

const setup = ref<TwoStepSetup>({ secret: '', qr: '' })

const recoveryCodes = ref<string[]>([])

const saving = ref(false)

const codeLabel = computed(() =>
	step.value === 'scan'
		? t('settings.common.twoStep.code')
		: t('settings.common.twoStep.codeOrRecovery')
)

const submitText = computed(() => {
	if (step.value === 'password') return t('settings.common.twoStep.next')
	if (step.value === 'scan') return t('settings.common.twoStep.turnOn')
	return t('settings.common.twoStep.turnOff')
})

const canSubmit = computed(() => {
	const needsPassword = step.value !== 'scan'
	const needsCode = step.value !== 'password'
	return (!needsPassword || password.value !== '') && (!needsCode || code.value.trim() !== '')
})

/** Opens a step; nothing typed or shown before stays behind */
const open = (next: Step) => {
	step.value = next
	password.value = ''
	code.value = ''
	if (next !== 'scan') setup.value = { secret: '', qr: '' }
}

const loadStatus = async () => {
	const res = await getTwoStepStatus()
	if (isObject<TwoStepStatus>(res)) status.value = res
}

const submitStep = async () => {
	if (step.value === 'password') {
		const res = await setupTwoStep({ password: password.value })
		if (isObject<TwoStepSetup>(res)) {
			setup.value = res
			open('scan')
		}
		return
	}
	if (step.value === 'scan') {
		const res = await enableTwoStep({ code: code.value })
		if (isObject<{ recovery_codes: string[] }>(res)) recoveryCodes.value = res.recovery_codes
	} else {
		await disableTwoStep({ password: password.value, code: code.value })
	}
	open('idle')
	await loadStatus()
}

const handleSubmit = async () => {
	if (!canSubmit.value || saving.value) return
	saving.value = true
	try {
		await submitStep()
	} catch {
		// The request showed why; the form stays open for another try
		code.value = ''
	} finally {
		saving.value = false
	}
}

loadStatus()
</script>

<style lang="scss" scoped>
// Cameras need dark on white, also in the dark theme
.qr {
	width: 200px;
	height: 200px;
	border-radius: var(--radius);
	background: #fff;
}

.secret {
	overflow-wrap: anywhere;
	font-family: var(--font-mono, monospace);
}

.codes {
	display: grid;
	grid-template-columns: repeat(2, max-content);
	gap: 6px 32px;
	margin: 0;
	padding: 12px 16px;
	border-radius: var(--radius);
	background: var(--color-bg-2);
	font-family: var(--font-mono, monospace);
	list-style: none;
}
</style>
