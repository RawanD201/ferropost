<template>
	<div class="csv">
		<div class="csv-head">
			<span>{{ $t('contacts.csv.hint') }}</span>
			<n-button text type="primary" @click="handleDownload">
				{{ $t('contacts.csv.download') }}
			</n-button>
		</div>
		<pre class="csv-code">{{ example }}</pre>
	</div>
</template>

<script lang="ts" setup>
const example = `email,attributes
anna@example.com,"{""city"": ""Oslo"", ""plan"": ""free""}"
ben@example.com,"{""city"": ""Lyon"", ""plan"": ""team""}"`

const handleDownload = () => {
	const url = URL.createObjectURL(new Blob([example], { type: 'text/csv' }))
	const link = document.createElement('a')
	link.href = url
	link.download = 'example_recipients.csv'
	link.click()
	URL.revokeObjectURL(url)
}
</script>

<style lang="scss" scoped>
.csv {
	width: 100%;
	margin-top: 10px;
}

.csv-head {
	display: flex;
	justify-content: space-between;
	gap: 16px;
	margin-bottom: 6px;
	color: var(--color-text-3);
}

.csv-code {
	margin: 0;
	padding: 10px 12px;
	overflow-x: auto;
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 18px;
	background: var(--color-bg-3);
	border: 1px solid var(--color-border-1);
	border-radius: var(--radius);
}
</style>
