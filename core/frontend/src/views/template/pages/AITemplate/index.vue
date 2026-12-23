<template>
	<div class="ai-page">
		<div class="page-head">
			<div class="bt-title mb-0!">{{ $t('template.ai.title') }}</div>
			<span class="text-desc">{{ chatInfo.domain }}</span>
			<n-button class="ml-auto" type="primary" :disabled="!previewCode || isChat" @click="goToSendEmail">
				{{ $t('template.ai.send') }}
			</n-button>
		</div>

		<div class="sheet">
			<section class="chat">
				<div class="answers" @wheel="handleScroll">
					<n-scrollbar ref="chatScrollRef">
						<div ref="scrollWrapperRef" class="messages">
							<div v-if="chatRecord.size === 0" class="greeting">
								<div class="greeting-title">{{ $t('template.ai.greeting') }}</div>
								<div>{{ $t('template.ai.greetingText') }}</div>
							</div>
							<div v-for="[key, parts] in chatRecord" :key="key">
								<div class="question">{{ getQuestion(key) }}</div>
								<div class="answer">
									<markdown-render
										v-for="(part, index) in parts"
										:key="index"
										:content="removeSignCode(part)"
										:chat-record-key="key"
										@code-render="handleCodeRender">
									</markdown-render>
									<div
										v-if="generateShow && isChat && key === currentChatRecordKey"
										class="flex items-center gap-8px text-desc">
										<n-spin :size="14" />
										{{ $t('template.ai.writing') }}
									</div>
								</div>
								<div v-if="parts.length > 0" class="answer-tools">
									<n-button
										size="tiny"
										quaternary
										:disabled="isChat"
										@click="handleRegenerate(key)">
										<template #icon><i class="i-lucide-refresh-cw"></i></template>
										{{ $t('template.ai.buttons.regenerate') }}
									</n-button>
									<n-popover v-if="usageRecord.get(key)" trigger="hover">
										<template #trigger>
											<n-button size="tiny" quaternary>
												<template #icon><i class="i-lucide-info"></i></template>
												{{ $t('template.ai.buttons.info') }}
											</n-button>
										</template>
										<div class="usage">
											<template v-for="(count, name) in usageRecord.get(key)" :key="name">
												<span>{{ usageLabel(name) }}</span>
												<span class="text-right">{{ count }}</span>
											</template>
										</div>
									</n-popover>
								</div>
							</div>
						</div>
					</n-scrollbar>
				</div>

				<div class="composer">
					<n-input
						v-model:value="questionContent"
						type="textarea"
						:autosize="{ minRows: 3, maxRows: 8 }"
						:placeholder="$t('template.ai.welcomeMessage', { domain: chatInfo.domain })"
						@keydown.enter="e => sendChat(store, e)">
					</n-input>
					<div class="composer-tools">
						<n-select
							v-model:value="currentModelTitle"
							class="w-150px"
							size="small"
							:aria-label="$t('template.ai.model')"
							:placeholder="$t('template.ai.model')"
							:options="modelList"
							:consistent-menu-width="false"
							label-field="title"
							value-field="title"
							@update:value="changeModel">
						</n-select>
						<n-checkbox v-model:checked="useSpinTax">Spintax</n-checkbox>
						<n-input-number
							v-if="useSpinTax"
							v-model:value="spinTaxLength"
							class="w-56px"
							size="small"
							:min="1"
							:show-button="false"
							:title="$t('template.ai.spintax.label')"
							:input-props="{ 'aria-label': $t('template.ai.spintax.label') }">
						</n-input-number>
						<n-button
							v-if="isChat"
							class="ml-auto"
							size="small"
							:aria-label="$t('template.ai.buttons.stop')"
							:title="$t('template.ai.buttons.stop')"
							@click="stopChat(store)">
							<i class="i-lucide-square"></i>
						</n-button>
						<n-button
							v-else
							class="ml-auto"
							size="small"
							type="primary"
							:disabled="!questionContent.trim()"
							:aria-label="$t('template.ai.buttons.send')"
							:title="$t('template.ai.buttons.send')"
							@click="sendChat(store)">
							<i class="i-lucide-arrow-up text-16px"></i>
						</n-button>
					</div>
				</div>
			</section>

			<section class="mail">
				<div class="mail-head">
					<div class="mail-title" :title="previewTit">{{ previewTit }}</div>
					<span v-if="previewStatus === 'edit'" class="text-12px text-desc whitespace-nowrap">
						{{ $t('template.ai.tips.saveShortcut') }}
					</span>
					<n-radio-group v-model:value="previewStatus">
						<n-radio-button value="view">{{ $t('template.ai.buttons.view') }}</n-radio-button>
						<n-radio-button value="edit">{{ $t('template.ai.buttons.edit') }}</n-radio-button>
					</n-radio-group>
				</div>
				<div class="mail-body">
					<bt-editor
						v-if="previewStatus === 'edit'"
						v-model:value="previewCode"
						@save="saveCodeChange(store)">
					</bt-editor>
					<iframe
						v-else-if="previewHtml"
						sandbox="allow-popups allow-popups-to-escape-sandbox"
						:title="$t('template.ai.buttons.view')"
						:srcdoc="previewHtml">
					</iframe>
					<div v-else class="mail-empty">
						<i class="i-lucide-mail-open text-28px"></i>
						{{ $t('template.ai.empty') }}
					</div>
				</div>
			</section>
		</div>
	</div>
</template>

<script setup lang="ts">
import { refThrottled } from '@vueuse/core'
import { useGlobalStore } from '@/store'
import {
	initialTemplateInfo,
	sendChat,
	removeHtmlCodeBlockMarkers,
	getHtmlTemplateContent,
	saveCodeChange,
	stopChat,
	removeSignCode,
	getContentFromTitleTags,
} from './controller'
import MarkdownRender from './components/MarkdownRender.vue'
import { useTemplateStore } from './store'
import { TemplateStore } from './dto'
import BtEditor from '@/components/base/bt-editor/index.vue'

const { t, te } = useI18n()
const globalStore = useGlobalStore()
const router = useRouter()
const store = useTemplateStore()
provide<TemplateStore>('modelStore', store)
const {
	chatId,
	modelList,
	currentModelTitle,
	previewCode,
	questionContent,
	chatRecord,
	currentChatRecordKey,
	currentModel,
	isChat,
	generateShow,
	chatScrollRef,
	scrollWrapperRef,
	scrollable,
	chatInfo,
	previewTit,
	usageRecord,
	useSpinTax,
	spinTaxLength,
} = store
const route = useRoute()

const previewStatus = ref<'view' | 'edit'>('view')

// The frame reloads on every change, so follow a streamed answer more slowly
const previewHtml = refThrottled(previewCode, 500)

chatId.value = route.params.chatId as string

/**
 * @description Handle model select
 */
function changeModel(_: string, options: any) {
	currentModel.value = options
}

/**
 * @description Get html template code content
 */
getHtmlTemplateContent(store)

/**
 * @description Initial chatInfo and modelList
 */
initialTemplateInfo(store)

const usageLabel = (name: string) => {
	const key = `template.ai.usage.${name}`
	return te(key) ? t(key) : name
}

/**
 * @description Render page code
 */
function handleCodeRender(data: { code: string; key: string }) {
	if (data.key == currentChatRecordKey.value) {
		previewCode.value = removeSignCode(removeHtmlCodeBlockMarkers(data.code))
		previewTit.value = getContentFromTitleTags(previewCode.value)
	}
}

// The question without the number that keeps repeated questions apart
const getQuestion = (key: string) => key.slice(0, key.lastIndexOf('_+_'))

/**
 * @description Ask the same question again
 */
function handleRegenerate(key: string) {
	questionContent.value = getQuestion(key)
	sendChat(store)
}

/**
 * @description Listen scroll wrapper for height-change
 */
function scrollWrapperHeightChange(timer?: any, index = 0) {
	let timeoutTimer = timer || null
	let startIndex = index
	if (startIndex >= 6) {
		return
	}
	if (!scrollWrapperRef.value) return
	if (timeoutTimer) {
		clearTimeout(timer)
		timeoutTimer = null
	}
	if (scrollWrapperRef.value.offsetHeight) {
		chatScrollRef.value.scrollTo({ left: 0, top: scrollWrapperRef.value.offsetHeight })
		startIndex++
		return
	} else {
		startIndex++
		timeoutTimer = setTimeout(() => {
			scrollWrapperHeightChange(timeoutTimer, startIndex)
		}, 100)
	}
}
/**
 * @description If user scroll then stop n-scrollbar behavior
 */
function handleScroll(event: WheelEvent) {
	if (event.deltaY < 0) {
		scrollable.value = false
	}
}

/**
 * @description Go to send email
 */
async function goToSendEmail() {
	if (!(await saveCodeChange(store))) return
	globalStore.temp_subject = previewTit.value
	router.push({
		path: '/market/task/edit',
		query: {
			chat_id: chatInfo.value.chatId,
		},
	})
}

onMounted(() => {
	scrollWrapperHeightChange()
})
</script>

<style lang="scss" scoped>
.ai-page {
	display: flex;
	flex-direction: column;
	gap: 16px;
	height: 100%;
	padding: 24px;
	overflow: hidden;

	@media (max-width: 760px) {
		padding: 16px;
		overflow: auto;
	}
}

.page-head {
	display: flex;
	align-items: center;
	gap: 12px;
}

// One sheet: the chat on the left, the mail on the right
.sheet {
	flex: 1;
	display: flex;
	min-height: 0;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);
	overflow: hidden;

	@media (max-width: 760px) {
		flex-direction: column;
		flex: none;
	}
}

.chat {
	flex: none;
	display: flex;
	flex-direction: column;
	width: 38%;
	min-width: 360px;
	max-width: 480px;
	border-right: 1px solid var(--color-border-1);

	@media (max-width: 760px) {
		width: 100%;
		min-width: 0;
		max-width: none;
		height: 60vh;
		border-right: none;
		border-bottom: 1px solid var(--color-border-1);
	}
}

.answers {
	flex: 1;
	min-height: 0;
}

.messages {
	display: flex;
	flex-direction: column;
	gap: 24px;
	padding: 20px;
}

.greeting {
	padding-top: 24px;
	color: var(--color-text-3);
}

.greeting-title {
	margin-bottom: 4px;
	font-size: 16px;
	font-weight: 600;
	color: var(--color-text-1);
}

.question {
	width: fit-content;
	max-width: 88%;
	margin: 0 0 16px auto;
	padding: 8px 12px;
	border-radius: 8px;
	background: var(--color-primary-2);
	white-space: pre-wrap;
	overflow-wrap: anywhere;
}

.answer {
	display: flex;
	flex-direction: column;
	gap: 12px;
	line-height: 1.6;
	overflow-wrap: anywhere;

	:deep(a) {
		text-decoration: underline;
	}

	:deep(p + p) {
		margin-top: 8px;
	}

	:deep(ul),
	:deep(ol) {
		padding-left: 20px;
	}
}

.answer-tools {
	display: flex;
	gap: 4px;
	margin: 8px 0 0 -6px;
}

.usage {
	display: grid;
	grid-template-columns: auto auto;
	gap: 4px 16px;
	font-variant-numeric: tabular-nums;
}

.composer {
	padding: 12px 16px 16px;
	border-top: 1px solid var(--color-border-1);
}

.composer-tools {
	display: flex;
	align-items: center;
	gap: 10px;
	margin-top: 10px;
}

.mail {
	flex: 1;
	display: flex;
	flex-direction: column;
	min-width: 0;
}

.mail-head {
	display: flex;
	align-items: center;
	gap: 12px;
	padding: 10px 16px;
	border-bottom: 1px solid var(--color-border-1);
}

.mail-title {
	flex: 1;
	min-width: 0;
	overflow: hidden;
	font-weight: 600;
	text-overflow: ellipsis;
	white-space: nowrap;
}

.mail-body {
	flex: 1;
	min-height: 0;

	iframe {
		display: block;
		width: 100%;
		height: 100%;
	}
}

.mail-empty {
	display: flex;
	flex-direction: column;
	align-items: center;
	justify-content: center;
	gap: 12px;
	height: 100%;
	color: var(--color-text-3);
}
</style>
