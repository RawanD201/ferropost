import { render, StyleValue } from 'vue'
import { storeToRefs } from 'pinia'
import { useEmailEditorStore } from '../store'
import { BaseConfig, BaseStyle } from '../types/base'
import { useStyle } from './useStyle'
import { copyrightVNode } from '../config/config'

export const useHtml = () => {
	const store = useEmailEditorStore()
	const {
		columnsSource,
		columnsMap,
		columnsConfigMap,
		cellMap,
		cellConfigMap,
		blockMap,
		blockConfigMap,
		pageConfig,
	} = storeToRefs(store)

	const { configToStyle } = useStyle()

	const html = ref('')

	const generateHtml = () => {
		html.value = columnsSourceToTable().outerHTML
	}

	const columnsSourceToTable = () => {
		const columnTrMap = columnToTr()
		const table = document.createElement('table')
		table.style.backgroundColor = pageConfig.value.style.backgroundColor || '#fff'
		table.style.fontFamily = pageConfig.value.style.fontFamily || "Arial, 'Helvetica Neue', Helvetica, 'PingFang SC', 'Microsoft YaHei', sans-serif"
		table.style.width = '100%'
		table.style.borderSpacing = '0'
		columnsSource.value.forEach(columnKey => {
			if (columnTrMap[columnKey]) {
				table.appendChild(columnTrMap[columnKey].dom)
			}
		})
		table.appendChild(cellToCopyright())
		return table
	}

	const columnToTr = () => {
		const tdMap = cellToTd()
		const trMap: Record<string, { dom: HTMLElement }> = {}
		Object.entries(columnsMap.value).forEach(([columnsKey, columns]) => {
			const tr = document.createElement('tr')
			const td = document.createElement('td')
			const div = document.createElement('div')
			const columnsConfig = columnsConfigMap.value[columnsKey]
			setElementStyle(tr, columnsConfig.containerStyle)
			setElementStyle(div, columnsConfig.style)
			div.style.width = pageConfig.value.style.width || 'auto'
			div.style.margin = '0 auto'
			const childTable = document.createElement('table')
			childTable.style.width = '100%'
			childTable.style.borderSpacing = '0'
			const childTableTr = document.createElement('tr')
			columns.children.forEach(cellKey => {
				childTableTr.appendChild(tdMap[cellKey].dom)
			})
			childTable.appendChild(childTableTr)
			div.appendChild(childTable)
			td.appendChild(div)
			tr.appendChild(td)
			trMap[columnsKey] = {
				dom: tr,
			}
		})

		return trMap
	}

	const cellToCopyright = () => {
		const tr = document.createElement('tr')
		const td = document.createElement('td')
		render(copyrightVNode, td)
		tr.appendChild(td)
		return tr
	}

	const cellToTd = () => {
		const blockMap = compToElement()
		const tdMap: Record<string, { dom: HTMLElement }> = {}
		Object.entries(cellMap.value).forEach(([cellKey, cell]) => {
			const cellTd = document.createElement('td')
			cellTd.style.width = `${cell.width}%`
			setElementStyle(cellTd, cellConfigMap.value[cellKey].style)
			cell.children.forEach(blockKey => {
				if (!blockMap[blockKey]) return
				cellTd.appendChild(blockMap[blockKey].dom)
			})

			tdMap[cellKey] = {
				dom: cellTd,
			}
		})
		return tdMap
	}

	const compToElement = () => {
		const elementMap: Record<
			string,
			{
				dom: HTMLElement
				config: BaseConfig
			}
		> = {}

		Object.keys(blockMap.value).forEach(blockKey => {
			const block = blockMap.value[blockKey]
			const blockConfig = blockConfigMap.value[blockKey]

			const containerDom = document.createElement('div')
			setElementStyle(containerDom, blockConfig.containerStyle)

			switch (block.type) {
				case 'button':
					containerDom.appendChild(buttonToElement(blockConfig))
					break
				case 'link':
					containerDom.appendChild(linkToElement(blockConfig))
					break
				case 'divider':
					containerDom.appendChild(dividerToElement(blockConfig))
					break
				case 'header':
					containerDom.appendChild(headerToElement(blockConfig))
					break
				case 'text':
					containerDom.appendChild(textToElement(blockConfig))
					break
				case 'image':
					containerDom.appendChild(imageToElement(blockConfig))
					break
				case 'menu':
					containerDom.appendChild(menuToElement(blockConfig))
					break
			}

			elementMap[blockKey] = {
				dom: containerDom,
				config: blockConfig,
			}
		})
		return elementMap
	}

	const setElementStyle = (elDom: HTMLElement, configStyle: BaseStyle) => {
		const style = configToStyle(configStyle)
		Object.entries(style).forEach(([key, value]) => {
			elDom.style[key as keyof StyleValue] = value
		})
	}

	/**
	 * @description Mail clients add margins to paragraphs
	 */
	const setDefaultStyle = (content: string) => {
		return content.replace('<p>', '<p style="margin: 0;">')
	}

	const buttonToElement = (config: BaseConfig) => {
		const elDom = document.createElement('a')
		elDom.href = config.attr.href ?? ''
		elDom.target = config.attr.target ?? ''
		elDom.innerHTML = setDefaultStyle(config.attr.content ?? '')
		setElementStyle(elDom, config.style)
		return elDom
	}

	const linkToElement = (config: BaseConfig) => {
		const elDom = document.createElement('a')
		elDom.href = config.attr.href ?? ''
		elDom.target = config.attr.target ?? ''
		elDom.innerHTML = setDefaultStyle(config.attr.content ?? '')
		setElementStyle(elDom, config.style)
		return elDom
	}

	const dividerToElement = (config: BaseConfig) => {
		const elDom = document.createElement('hr')
		setElementStyle(elDom, config.style)
		return elDom
	}

	const headerToElement = (config: BaseConfig) => {
		const elDom = document.createElement('div')
		elDom.innerHTML = setDefaultStyle(config.attr.content ?? '')
		setElementStyle(elDom, config.style)
		return elDom
	}

	const textToElement = (config: BaseConfig) => {
		const elDom = document.createElement('div')
		elDom.innerHTML = setDefaultStyle(config.attr.content ?? '')
		setElementStyle(elDom, config.style)
		return elDom
	}

	const imageToElement = (config: BaseConfig) => {
		const elDom = document.createElement('img')
		elDom.src = config.attr.src ?? ''
		elDom.alt = config.attr.alt ?? ''
		if (config.attr.href) {
			const aDom = document.createElement('a')
			aDom.href = config.attr.href ?? ''
			aDom.target = config.attr.target ?? ''
			elDom.style.width = '100%'
			aDom.appendChild(elDom)
			setElementStyle(aDom, config.style)
			return aDom
		}
		setElementStyle(elDom, config.style)
		return elDom
	}

	const menuToElement = (config: BaseConfig) => {
		const elDom = document.createElement('div')
		config.attr.links?.forEach(item => {
			const linkDom = document.createElement('a')
			setElementStyle(linkDom, config.style)
			linkDom.href = item.href
			linkDom.target = config.attr.target ?? ''
			linkDom.textContent = item.label
			elDom.appendChild(linkDom)
		})
		return elDom
	}

	return {
		html,
		generateHtml,
	}
}
