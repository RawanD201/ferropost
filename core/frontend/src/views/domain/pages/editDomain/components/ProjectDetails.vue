<template>
	<div>
		<edit-section
			:title="$t('domain.edit.projectDetails.title')"
			:text="$t('domain.edit.projectDetails.help')">
			<n-form>
				<n-form-item :label="$t('domain.edit.projectDetails.projectName')" required>
					<n-input v-model:value="project_name" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.projectDetails.description')">
					<n-input v-model:value="description" type="textarea" :rows="5" placeholder=""></n-input>
				</n-form-item>
			</n-form>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.projectDetails.brandLogos')"
			:text="$t('domain.edit.projectDetails.logoSystemDesc')">
			<div class="grid grid-cols-3 gap-16px">
				<logo-upload
					v-for="logo in logos"
					:key="logo.tag"
					:title="logo.title"
					:help="logo.help"
					:src="logo.src.value"
					@select="file => handleSelectLogo(logo, file)">
				</logo-upload>
			</div>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.projectDetails.pictures')"
			:text="$t('domain.edit.projectDetails.picturesHelp')">
			<found-pictures :key="uploads" :domain="domain"></found-pictures>
		</edit-section>

		<edit-section
			:title="$t('domain.edit.projectDetails.knowledgeBase')"
			:text="$t('domain.edit.projectDetails.knowledgeHelp')">
			<ul v-if="knowledge_base.length > 0" class="files">
				<li v-for="item in knowledge_base" :key="item.kid" class="file">
					<div class="min-w-0">
						<div class="file-title truncate" :title="item.title">{{ item.title }}</div>
						<div class="file-time">
							{{
								$t('domain.edit.projectDetails.updated', {
									time: formatTime(item.update_time, 'yyyy-MM-dd HH:mm'),
								})
							}}
						</div>
					</div>
					<bt-row-actions :actions="fileActions(item)"></bt-row-actions>
				</li>
			</ul>
			<p v-else class="mb-12px text-desc">{{ $t('domain.edit.projectDetails.noFiles') }}</p>
			<n-button @click="openNewKnowledge">
				{{ $t('domain.edit.projectDetails.newFile') }}
			</n-button>
		</edit-section>

		<!-- Add or edit a file -->
		<n-modal
			v-model:show="knowledgeModalShow"
			preset="card"
			class="w-640px!"
			:mask-closable="false"
			:title="
				isEditKnowledge
					? $t('domain.edit.projectDetails.editKnowledgeFile')
					: $t('domain.edit.projectDetails.newKnowledgeFile')
			">
			<n-form>
				<n-form-item :label="$t('domain.edit.projectDetails.fileName')">
					<n-input v-model:value="knowledgeTitle" placeholder=""></n-input>
				</n-form-item>
				<n-form-item :label="$t('domain.edit.projectDetails.content')" :show-feedback="false">
					<n-input
						v-model:value="knowledgeContent"
						type="textarea"
						:rows="12"
						placeholder=""></n-input>
				</n-form-item>
			</n-form>
			<template #footer>
				<div class="flex justify-end gap-12px">
					<n-button @click="closeKnowledgeModal">{{ $t('common.actions.cancel') }}</n-button>
					<n-button
						type="primary"
						:disabled="!knowledgeTitle || !knowledgeContent"
						@click="saveKnowledge">
						{{ isEditKnowledge ? $t('common.actions.save') : $t('common.actions.create') }}
					</n-button>
				</div>
			</template>
		</n-modal>

		<n-modal
			v-model:show="knowledgeBasePreview"
			preset="card"
			class="w-760px!"
			:title="knowledgeBasePreviewTit">
			<!-- markdown-it leaves HTML in the text escaped -->
			<!-- eslint-disable-next-line vue/no-v-html -->
			<div class="file-preview" v-html="previewHtml"></div>
		</n-modal>
	</div>
</template>

<script setup lang="ts">
import type { Ref } from 'vue'
import markdownIt from 'markdown-it'
import { confirm, formatTime } from '@/utils'
import type { RowAction } from '@/components/base/bt-row-actions/index.vue'
import {
	getProjectDetail,
	createKnowledgeBase,
	closeKnowledgeModal,
	openEditKnowledge,
	openNewKnowledge,
	updateKnowledgeBase,
	deleteKnowledgeBase,
	previewKnowledgeBaseContent,
	uploadImage,
} from '../controller/projectDetail.controller'
import { getEditDomainStoreData } from '../store'
import { KnowledgeBase } from '../dto'

import EditSection from './EditSection.vue'
import FoundPictures from './FoundPictures.vue'
import LogoUpload from './LogoUpload.vue'

const { t } = useI18n()

const {
	project_name,
	description,
	primary_logo,
	secondary_logo,
	favicon,
	knowledge_base,
	knowledgeModalShow,
	isEditKnowledge,
	knowledgeTitle,
	knowledgeContent,
	knowledge_base_content,
	knowledgeBasePreview,
	knowledgeBasePreviewTit,
} = getEditDomainStoreData()

const route = useRoute()

const domain = route.params.domain as string

const md = markdownIt()

const previewHtml = computed(() => md.render(knowledge_base_content.value || ''))

getProjectDetail(domain)

interface Logo {
	/** What the server files the image under */
	tag: string
	title: string
	help: string
	src: Ref<string>
}

const logos: Logo[] = [
	{
		tag: 'primary logo',
		title: t('domain.edit.projectDetails.primaryLogo'),
		help: t('domain.edit.projectDetails.primaryLogoDesc'),
		src: primary_logo,
	},
	{
		tag: 'secondary logo',
		title: t('domain.edit.projectDetails.secondaryLogo'),
		help: t('domain.edit.projectDetails.secondaryLogoDesc'),
		src: secondary_logo,
	},
	{
		tag: 'favicon',
		title: t('domain.edit.projectDetails.favicon'),
		help: t('domain.edit.projectDetails.faviconDesc'),
		src: favicon,
	},
]

/** An uploaded logo is one of the pictures, too */
const uploads = ref(0)

// The server makes an uploaded logo the project's logo; show it
const handleSelectLogo = (logo: Logo, file: File) => {
	const reader = new FileReader()
	reader.onload = async () => {
		const url = await uploadImage(domain, reader.result as string, file.name, logo.tag, logo.tag)
		if (!url) return
		logo.src.value = url
		uploads.value++
	}
	reader.readAsDataURL(file)
}

const fileActions = (item: KnowledgeBase): RowAction[] => [
	{ key: 'edit', label: t('common.actions.edit'), onClick: () => openEditKnowledge(item) },
	{
		key: 'preview',
		label: t('common.actions.preview'),
		onClick: () => previewKnowledgeBaseContent(item),
	},
	{
		key: 'delete',
		label: t('common.actions.delete'),
		danger: true,
		onClick: () => handleDelete(item),
	},
]

const saveKnowledge = () => {
	if (isEditKnowledge.value) {
		updateKnowledgeBase(domain)
	} else {
		createKnowledgeBase(domain)
	}
}

const handleDelete = (item: KnowledgeBase) => {
	confirm({
		title: t('domain.edit.projectDetails.deleteTitle'),
		content: t('domain.edit.projectDetails.sureDel', { name: item.title }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: () => deleteKnowledgeBase(domain, item),
	})
}
</script>

<style scoped lang="scss">
.files {
	margin: 0 0 12px;
	padding: 0;
	list-style: none;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
}

.file {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 24px;
	padding: 12px 16px;

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.file-title {
	font-weight: 500;
	color: var(--color-text-1);
}

.file-time {
	margin-top: 2px;
	font-size: 12px;
	color: var(--color-text-3);
}

.file-preview {
	max-height: 70vh;
	overflow: auto;
	line-height: 1.6;

	:deep(img) {
		max-width: 100%;
	}

	:deep(p),
	:deep(ul),
	:deep(ol),
	:deep(h1),
	:deep(h2),
	:deep(h3) {
		margin-bottom: 12px;
	}
}
</style>
