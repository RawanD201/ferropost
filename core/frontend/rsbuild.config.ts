import AutoImport from 'unplugin-auto-import/rspack'
import Components from 'unplugin-vue-components/rspack'
import { createRequire } from 'node:module'
import { defineConfig, rspack } from '@rsbuild/core'
import { pluginBabel } from '@rsbuild/plugin-babel'
import { pluginVue } from '@rsbuild/plugin-vue'
import { pluginVueJsx } from '@rsbuild/plugin-vue-jsx'
import { pluginSass } from '@rsbuild/plugin-sass'
import { pluginEslint } from '@rsbuild/plugin-eslint'
import { NaiveUiResolver } from 'unplugin-vue-components/resolvers'
import { pluginBasicSsl } from '@rsbuild/plugin-basic-ssl'
import { pluginCompress } from './build/compress'
import { getEnv } from './build/utils'

// The core that `pnpm dev` talks to; set SERVER_ADDRESS in .env.local
const serverAddress = getEnv('SERVER_ADDRESS') || 'https://127.0.0.1'

// Monaco holds a copy of DOMPurify, which a newer package would not replace:
// the build puts the package in its place. Fails when Monaco moves the file.
const { resolve } = createRequire(import.meta.url)
const monacosDompurify = resolve('monaco-editor/base/browser/dompurify/dompurify.js')

export default defineConfig({
	plugins: [
		pluginBabel({
			include: /\.(?:jsx|tsx)$/,
		}),
		pluginVue(),
		pluginVueJsx(),
		pluginSass(),
		pluginCompress(),
		...(serverAddress.startsWith('https:') ? [pluginBasicSsl()] : []),
		pluginEslint({
			eslintPluginOptions: {
				cwd: __dirname,
				configType: 'flat',
				extensions: ['.js', '.jsx', '.ts', '.tsx', '.vue'],
			},
		}),
	],
	tools: {
		rspack: {
			plugins: [
				new rspack.NormalModuleReplacementPlugin(/[\\/]dompurify\.js$/, result => {
					if (result.createData?.resource === monacosDompurify) {
						result.createData.resource = resolve('dompurify')
					}
				}),
				AutoImport({
					dts: 'types/auto-import.d.ts',
					imports: ['vue', 'vue-router', 'vue-i18n'],
					eslintrc: {
						enabled: true,
						filepath: '.eslintrc-auto-import.json',
					},
				}),
				Components({
					dts: 'types/components.d.ts',
					dirs: ['src/components/**/*'],
					extensions: ['vue', 'tsx'],
					resolvers: [NaiveUiResolver()],
				}),
			],
		},
	},
	html: {
		template: './index.html',
	},
	resolve: {
		extensions: ['.ts', '.tsx', '.mjs', '.js', '.jsx', '.json', '.d.ts'],
		alias: {
			'@': './src/',
			'@images': './src/assets/images/',
		},
	},
	source: {
		define: {
			'import.meta.env': JSON.stringify({
				API_URL_PREFIX: getEnv('API_URL_PREFIX'),
			}),
		},
	},
	server: {
		proxy: {
			'/api': {
				target: serverAddress,
				secure: false,
				changeOrigin: true,
				pathRewrite: { '^/api': '' },
			},
		},
	},
})
