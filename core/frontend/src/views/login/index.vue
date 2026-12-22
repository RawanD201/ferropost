<template>
	<div class="login">
		<div class="airmail"></div>
		<main class="sheet">
			<div class="brand">
				<bt-logo :size="40" />
				<span>Ferropost</span>
			</div>
			<h1 class="title">{{ t('login.title') }}</h1>
			<p class="subtitle">{{ t('login.subtitle') }}</p>

			<n-form ref="formRef" size="large" :show-require-mark="false" :model="form" :rules="rules">
				<n-form-item :label="t('login.form.usernamePlaceholder')" path="username">
					<n-input v-model:value="form.username" placeholder="" :input-props="{ autocomplete: 'username' }">
					</n-input>
				</n-form-item>
				<n-form-item :label="t('login.form.passwordPlaceholder')" path="password">
					<n-input
						v-model:value="form.password"
						class="password-input"
						type="password"
						show-password-on="click"
						placeholder=""
						:input-props="{ autocomplete: 'current-password' }"
						@keyup.enter="handleLogin">
					</n-input>
				</n-form-item>
				<n-form-item v-if="isCode" :label="t('login.form.captcha')" path="validate_code">
					<n-input
						v-model:value="form.validate_code"
						class="flex-1"
						placeholder=""
						:input-props="{ spellcheck: false }"
						@keydown.enter="handleLogin">
					</n-input>
					<n-spin size="small" :show="codeLoading">
						<div class="code" @click="getCode()">
							<img
								class="w-full h-full"
								:src="codeUrl"
								:title="t('login.form.changeCaptcha')"
								:alt="t('login.form.captcha')" />
						</div>
					</n-spin>
				</n-form-item>
				<n-form-item :show-label="false" :show-feedback="false">
					<n-button
						type="primary"
						size="large"
						class="mt-4px"
						:loading="loading"
						:disabled="loading"
						:block="true"
						@click="handleLogin">
						{{ t('login.form.loginButton') }}
					</n-button>
				</n-form-item>
			</n-form>
			<a class="source" :href="REPOSITORY_URL" target="_blank" rel="noopener">
				{{ t('layout.sourceCode') }}
			</a>
		</main>
	</div>
</template>

<script lang="ts" setup>
import { REPOSITORY_URL } from '@/config/links'
import { useUserStore } from '@/store'
import { isObject } from '@/utils'
import { getValidateCode, login } from '@/api/modules/user'

const { t } = useI18n()

const router = useRouter()
const userStore = useUserStore()

const formRef = useTemplateRef('formRef')

const isCode = ref(false)

const codeUrl = ref('')

const codeLoading = ref(false)

const form = reactive({
	username: '',
	password: '',
	validate_code: '',
	validate_code_id: '',
})

const rules = {
	username: {
		required: true,
		message: t('login.validation.usernameRequired'),
		trigger: ['blur', 'input'],
	},
	password: {
		required: true,
		message: t('login.validation.passwordRequired'),
		trigger: ['blur', 'input'],
	},
	validate_code: {
		required: true,
		trigger: ['blur', 'input'],
		message: t('login.validation.captchaRequired'),
	},
}

interface CodeResponse {
	mustValidateCode: boolean
	validateCodeBase64: string
	validateCodeId: string
}

const getCode = async () => {
	try {
		codeLoading.value = true
		const res = await getValidateCode()
		if (isObject<CodeResponse>(res)) {
			isCode.value = res.mustValidateCode
			if (res.mustValidateCode) {
				codeUrl.value = res.validateCodeBase64
				form.validate_code_id = res.validateCodeId
			}
		}
	} finally {
		codeLoading.value = false
	}
}

const loading = ref(false)

interface LoginResponse {
	token: string
	refresh_token: string
	ttl: number
}

const handleLogin = async () => {
	try {
		await formRef.value?.validate()
		loading.value = true
		const res = await login(toRaw(form))
		if (isObject<LoginResponse>(res)) {
			userStore.setLoginInfo({
				token: res.token,
				refresh_token: res.refresh_token,
				ttl: res.ttl,
			})
			setTimeout(() => {
				router.push('/')
			}, 1000)
		}
	} catch {
		getCode()
	} finally {
		loading.value = false
	}
}

getCode()
</script>

<style lang="scss" scoped>
.login {
	position: relative;
	display: flex;
	flex-direction: column;
	align-items: center;
	justify-content: center;
	min-height: 100%;
	padding: 48px 24px;
	background: var(--color-bg-2);
}

// The striped edge of an airmail envelope
.airmail {
	position: absolute;
	inset: 0 0 auto;
	height: 12px;
	background: repeating-linear-gradient(
		-45deg,
		var(--color-brand-1) 0 20px,
		var(--color-bg-1) 20px 34px,
		var(--color-primary-1) 34px 54px,
		var(--color-bg-1) 54px 68px
	);
}

.sheet {
	width: 100%;
	max-width: 380px;
}

.brand {
	display: flex;
	align-items: center;
	gap: 12px;
	margin-bottom: 40px;
	font-size: 20px;
	font-weight: 600;
	letter-spacing: -0.01em;
}

.title {
	margin: 0 0 6px;
	font-size: 28px;
	line-height: 34px;
	font-weight: 600;
	letter-spacing: -0.02em;
}

.subtitle {
	margin-bottom: 28px;
	font-size: 14px;
	color: var(--color-text-2);
}

.source {
	display: inline-block;
	margin-top: 28px;
	font-size: 12px;
	color: var(--color-text-3);

	&:hover {
		color: var(--color-text-2);
	}
}

.code {
	width: 120px;
	height: 40px;
	margin-left: 12px;
	border: 1px solid var(--color-border-2);
	border-radius: var(--radius);
	background: #fff;
	overflow: hidden;
	cursor: pointer;
}
</style>
