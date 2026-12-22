export type ColumnType = 'columns'

export type CellType = 'cell'

export type ButtonType = 'button'

export type LinkType = 'link'

export type DividerType = 'divider'

export type HeaderType = 'header'

export type TextType = 'text'

export type ImageType = 'image'

export type MenuType = 'menu'

export type HtmlType = 'html'

/**
 * @description All block types
 */
export type BlockType =
	| ColumnType
	| 'placeholder'
	| CellType
	| ButtonType
	| LinkType
	| DividerType
	| HeaderType
	| TextType
	| ImageType
	| MenuType
	| HtmlType // HTML

/**
 * @description A block
 */
export type BlockBaseType = {
	key: string
	name: string
	type: BlockType
}

/**
 * @description A row of columns
 */
export type BlockColumnsType = BlockBaseType & {
	children: string[]
}

/**
 * @description One column of a row
 */
export type BlockCellType = BlockBaseType & {
	width: number
	children: string[]
}

export type BaseMeta = {
	createdAt: string
	updatedAt: string
	version: string // Version of the saved format
	locked?: boolean
}

/**
 * @description One value for all sides (`all`), or one per side when `more` is on
 */
export type MoreStyle<K> = {
	more: boolean
	all: K
	top: K
	right: K
	bottom: K
	left: K
}

export type BorderStyle = {
	color: string
	width: string
	style: string
}

export type BaseStyle = {
	display?: 'inline-block' | 'block' | 'inline'
	width?: string
	height?: string
	backgroundColor?: string
	textAlign?: 'left' | 'center' | 'right'
	padding?: MoreStyle<string>
	border?: MoreStyle<BorderStyle>
	borderRadius?: MoreStyle<string>
	fontWeight?: string
	fontSize?: string
	lineHeight?: string
	letterSpacing?: string
	color?: string
	verticalAlign?: 'top' | 'middle' | 'bottom'
	borderTop?: BorderStyle
	layout?: 'horizontal' | 'vertical'
	boxSizing?: 'border-box' | 'content-box'
	textDecoration?: string
	margin?: string
	fontFamily?: string
}

/**
 * @description Content and links of a block
 */
export type BaseAttr = {
	href?: string
	target?: string
	content?: string
	src?: string
	alt?: string
	links?: { id: string; label: string; href: string }[]
}

/**
 * @description Everything saved for a block, column or row
 */
export type BaseConfig = {
	key: string
	name: string
	type: BlockType
	meta: BaseMeta
	style: BaseStyle
	// Style of the element around the block
	containerStyle: BaseStyle
	attr: BaseAttr
}

/**
 * @description Settings of the whole mail
 */
export type PageConfig = {
	meta: BaseMeta
	style: BaseStyle
}

export type ColumnMap = {
	[key: string]: BlockColumnsType
}

export type ColumnConfigMap = {
	[key: string]: BaseConfig
}

export type CellMap = {
	[key: string]: BlockCellType
}

export type CellConfigMap = {
	[key: string]: BaseConfig
}

export type BlockMap = {
	[key: string]: BlockBaseType
}

export type BlockConfigMap = {
	[key: string]: BaseConfig
}

/**
 * @description A block in the menu on the left
 */
export type MenuBlock = {
	type: BlockType
	name: string
	key: string
}

/**
 * @description Dragged from the menu: a row of columns
 */
export type DropAddColumnBlock = {
	type: 'ADD_COLUMNS_BLOCK'
	blockData: MenuBlock
}

/**
 * @description Dragged from the menu: any other block
 */
export type DropAddBaseBlock = {
	type: 'ADD_BASE_BLOCK'
	blockData: MenuBlock
}

/**
 * @description A row being moved
 */
export type DropSortColumnBlock = {
	type: 'SORT_COLUMNS_BLOCK'
	sourceIndex: number
	blockData: BlockColumnsType
}

/**
 * @description A block being moved
 */
export type DropSortBaseBlock = {
	type: 'SORT_BASE_BLOCK'
	sourceIndex: number
	sourceCellKey: string
	blockData: BlockBaseType
}

export type DropBaseBlock =
	| DropAddColumnBlock
	| DropAddBaseBlock
	| DropSortBaseBlock
	| DropSortColumnBlock

export type MoveLinkFunc = (id: string, to: number) => void

export type FindLinkFunc = (id: string) => { index: number }
