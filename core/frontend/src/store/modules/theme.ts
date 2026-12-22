import { defineStore } from 'pinia'
import { GlobalThemeOverrides } from 'naive-ui'

export default defineStore(
	'ThemeStore',
	() => {
		const theme = ref<'light' | 'dark'>('light')

		const getCssVar = (name: string) => {
			return getComputedStyle(document.documentElement).getPropertyValue(name).trim()
		}

		const getThemeOverrides = (): GlobalThemeOverrides => {
			const v = getCssVar
			const primary = {
				primaryColor: v('--color-primary-1'),
				primaryColorHover: v('--color-primary-hover-1'),
				primaryColorPressed: v('--color-primary-hover-1'),
				primaryColorSuppl: v('--color-primary-1'),
			}
			return {
				common: {
					...primary,
					lineHeight: '1.4',
					fontFamily: v('--font-sans'),
					fontFamilyMono: v('--font-mono'),
					fontSize: '13px',
					fontSizeSmall: '12px',
					fontSizeMedium: '13px',
					fontSizeLarge: '14px',
					borderRadius: '6px',
					borderRadiusSmall: '4px',
					fontWeightStrong: '600',
					// Text on filled buttons, badges and checkboxes
					baseColor: v('--color-button-text-1'),
					bodyColor: v('--color-bg-2'),
					cardColor: v('--color-bg-1'),
					modalColor: v('--color-bg-1'),
					popoverColor: v('--color-bg-1'),
					tableColor: v('--color-table-td-1'),
					inputColor: v('--color-bg-1'),
					actionColor: v('--color-bg-3'),
					hoverColor: v('--color-table-hover-1'),
					borderColor: v('--color-border-1'),
					dividerColor: v('--color-border-1'),
					textColor1: v('--color-text-1'),
					textColor2: v('--color-text-2'),
					textColor3: v('--color-text-3'),
					successColor: v('--color-success-1'),
					successColorHover: v('--color-success-1'),
					successColorPressed: v('--color-success-1'),
					successColorSuppl: v('--color-success-1'),
					warningColor: v('--color-warning-1'),
					warningColorHover: v('--color-warning-1'),
					warningColorPressed: v('--color-warning-1'),
					warningColorSuppl: v('--color-warning-1'),
					errorColor: v('--color-error-1'),
					errorColorHover: v('--color-error-1'),
					errorColorPressed: v('--color-error-1'),
					errorColorSuppl: v('--color-error-1'),
					infoColor: v('--color-primary-1'),
					infoColorHover: v('--color-primary-hover-1'),
					infoColorPressed: v('--color-primary-hover-1'),
					infoColorSuppl: v('--color-primary-1'),
					boxShadow2: v('--shadow-pop'),
					boxShadow3: v('--shadow-pop'),
				},
				Layout: {
					color: v('--color-bg-2'),
					textColor: v('--color-text-1'),
					headerColor: v('--color-bg-1'),
					siderColor: v('--color-nav-bg'),
					siderTextColor: v('--color-nav-text'),
				},
				Card: {
					color: v('--color-bg-1'),
					borderColor: v('--color-border-1'),
					borderRadius: '8px',
					titleFontSizeSmall: '14px',
					titleFontSizeMedium: '14px',
					titleFontWeight: '600',
					paddingMedium: '16px 20px 20px',
				},
				Form: {
					feedbackHeightMedium: '24px',
					feedbackHeightLarge: '22px',
					feedbackFontSizeMedium: '12px',
					feedbackFontSizeLarge: '12px',
					feedbackPadding: '2px 0 0',
					labelFontSizeTopMedium: '13px',
					labelFontSizeLeftMedium: '13px',
					labelPaddingVertical: '0 0 6px 0',
					labelPaddingHorizontal: '0 20px 0 0',
					labelFontWeight: '500',
				},
				Input: {
					border: `1px solid ${v('--color-border-2')}`,
				},
				InternalSelection: {
					border: `1px solid ${v('--color-border-2')}`,
				},
				Radio: {
					buttonColor: v('--color-radio-1'),
					buttonColorActive: v('--color-radio-2'),
					buttonTextColor: v('--color-text-2'),
					buttonTextColorHover: v('--color-text-1'),
					buttonTextColorActive: v('--color-text-1'),
					buttonBorderColor: 'transparent',
					buttonBorderColorHover: 'transparent',
					buttonBorderColorActive: 'transparent',
					buttonBoxShadowHover: 'none',
					buttonBoxShadowFocus: 'none',
					buttonBorderRadius: '4px',
					labelPadding: '0 0 0 8px',
				},
				Dialog: {
					contentMargin: '16px 0',
					borderRadius: '10px',
					titleFontSize: '16px',
					textColor: v('--color-text-1'),
				},
				DataTable: {
					thPaddingMedium: '10px 14px',
					tdPaddingMedium: '12px 14px',
					thColor: v('--color-table-th-1'),
					tdColor: v('--color-table-td-1'),
					tdColorHover: v('--color-table-hover-1'),
					borderColor: v('--color-border-1'),
					borderRadius: '8px',
				},
				Breadcrumb: {
					fontSize: '13px',
				},
				Switch: {
					railColorActive: v('--color-primary-1'),
				},
				Tabs: {
					tabBorderRadius: '6px',
					tabFontWeightActive: '600',
				},
				Progress: {
					textColorLineInner: v('--color-button-text-1'),
				},
				Button: {
					color: v('--color-bg-1'),
					colorHover: v('--color-bg-3'),
					border: `1px solid ${v('--color-border-2')}`,
				},
			}
		}

		const themeOverrides = ref<GlobalThemeOverrides>(getThemeOverrides())

		const setTheme = (val: 'light' | 'dark') => {
			theme.value = val
		}

		const changeTheme = () => {
			const isDarkMode = theme.value === 'dark'
			document.documentElement.setAttribute('theme-mode', isDarkMode ? 'dark' : '')
			nextTick(() => {
				themeOverrides.value = getThemeOverrides()
			})
		}

		return {
			theme,
			themeOverrides,
			setTheme,
			changeTheme,
		}
	},
	{
		persist: {
			pick: ['theme'],
		},
	}
)
