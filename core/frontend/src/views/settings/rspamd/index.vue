<template>
	<div class="rspamd">
		<router-link class="back" to="/settings/service">
			<i class="i-lucide-arrow-left"></i>
			{{ $t('layout.menu.service') }}
		</router-link>
		<div class="bt-title mb-0!">Rspamd</div>
		<iframe class="frame" title="Rspamd" :src="src"></iframe>
	</div>
</template>

<script lang="ts" setup>
import { isDev } from '@/utils'

const src = `${window.location.origin}${isDev ? '/api' : ''}/rspamd/`
</script>

<style lang="scss" scoped>
.rspamd {
	display: flex;
	flex-direction: column;
	gap: 12px;
	height: calc(100vh - var(--header-height));
	padding: 24px;
}

.back {
	display: inline-flex;
	align-items: center;
	gap: 6px;
	align-self: flex-start;
}

// Rspamd's own pages are light only
.frame {
	flex: 1;
	width: 100%;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: #fff;
}
</style>
