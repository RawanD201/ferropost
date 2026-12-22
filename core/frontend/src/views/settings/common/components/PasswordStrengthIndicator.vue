<template>
	<div class="strength" :class="level">
		<div class="steps" aria-hidden="true"><span></span><span></span><span></span></div>
		<span>
			{{ t('settings.common.security.passwordStrength', { level: t(levels[level]) }) }}
		</span>
	</div>
</template>

<script lang="ts" setup>
import { passwordLevel } from '../strength'

const { password } = defineProps({
	password: {
		type: String,
		required: true,
	},
})

const { t } = useI18n()

const levels = {
	weak: 'settings.common.security.strength.weak',
	medium: 'settings.common.security.strength.medium',
	strong: 'settings.common.security.strength.strong',
}

const level = computed(() => passwordLevel(password))
</script>

<style lang="scss" scoped>
.strength {
	display: flex;
	align-items: center;
	gap: 10px;
	margin-top: 8px;
	font-size: 12px;
	color: var(--color-text-3);

	--level-color: var(--color-error-1);

	&.medium {
		--level-color: var(--color-warning-1);
	}

	&.strong {
		--level-color: var(--color-success-1);
	}
}

.steps {
	display: grid;
	grid-template-columns: repeat(3, 32px);
	gap: 4px;

	span {
		height: 4px;
		border-radius: 2px;
		background: var(--color-bg-4);
	}
}

.weak .steps span:first-child,
.medium .steps span:nth-child(-n + 2),
.strong .steps span {
	background: var(--level-color);
}
</style>
