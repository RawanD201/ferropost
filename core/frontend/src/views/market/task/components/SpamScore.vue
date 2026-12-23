<template>
	<modal :title="t('market.task.spamScore.title')" :width="560" :footer="false">
		<div v-if="result" class="spam-score">
			<div class="head">
				<span class="score">{{ result.score }}</span>
				<n-tag :type="tagType" :bordered="false">
					{{ t(`market.task.spamScore.level.${result.level}`) }}
				</n-tag>
			</div>
			<p class="note">{{ t('market.task.spamScore.from', { score: result.spam_from }) }}</p>

			<template v-if="result.findings.length > 0">
				<h4>{{ t('market.task.spamScore.findings') }}</h4>
				<ul>
					<li v-for="item in result.findings" :key="item.name">
						<span class="points">+{{ item.score }}</span>
						<div class="what">
							<div>{{ item.description || item.name }}</div>
							<div class="found">{{ [item.name, ...item.found].join(' · ') }}</div>
						</div>
					</li>
				</ul>
			</template>
			<p v-else>{{ t('market.task.spamScore.nothing') }}</p>

			<p class="note">{{ t('market.task.spamScore.note') }}</p>
		</div>
	</modal>
</template>

<script lang="ts" setup>
import { useModal } from '@/hooks/modal/useModal'
import type { SpamScore } from '../interface'

const { t } = useI18n()

const result = ref<SpamScore | null>(null)

const tagType = computed(() => {
	const types = { good: 'success', doubtful: 'warning', spam: 'error' } as const
	return types[result.value?.level ?? 'good']
})

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) result.value = modalApi.getState<{ result: SpamScore }>().result
	},
})
</script>

<style lang="scss" scoped>
.head {
	display: flex;
	align-items: center;
	gap: 12px;
}

.score {
	font-size: 32px;
	font-weight: 600;
	line-height: 1.2;
	color: var(--color-text-1);
}

.note {
	margin: 8px 0 0;
	color: var(--color-text-3);
}

h4 {
	margin: 20px 0 4px;
}

ul {
	margin: 0;
	padding: 0;
	list-style: none;
}

li {
	display: flex;
	gap: 12px;
	padding: 10px 0;
	border-bottom: 1px solid var(--color-border-1);
}

.points {
	flex: none;
	width: 48px;
	font-variant-numeric: tabular-nums;
	color: var(--color-text-1);
}

.what {
	min-width: 0;
}

.found {
	font-size: 12px;
	overflow-wrap: anywhere;
	color: var(--color-text-3);
}
</style>
