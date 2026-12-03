# ERP 前端上传与预览组件一体化重构实施方案

> 本文档系统诊断 `erp-client` 当前上传组件（`FileUpload`）与预览体系割裂的根因，明确「只读专业核验保持解耦、表单录入与即时上传内部合一」的目标架构，给出 `FileUploadItem` 统一数据模型、统一灯箱 `FilePreviewDialog`、`PdfDocumentCanvas` 下沉、自动化 DOM `id` 兼容红线与 4 个可独立验收的渐进实施阶段。

---

## 1. 背景与现状诊断

### 1.1 典型问题拆解（以开单凭证 `SalesOrderCreateEvidenceField` 为例）

以 [sales-order-create-evidence-field.tsx](../../erp-client/features/sales-orders/components/sales-order-create-evidence-field.tsx) 为典型样本，当前页面呈现「上面一块已上传文件列表、下面一个完整虚线大上传框，且上传成功后反而丢失缩略图和预览按钮」的明显割裂感，原因如下：

1. **上传成功后丢失 `File` 上下文，导致缩略图与预览能力退化**：
   - 选择文件后立即触发 `useSalesOrderEvidenceUpload`（见 [use-sales-order-evidence.ts](../../erp-client/features/sales-orders/hooks/use-sales-order-evidence.ts)）调用 `/admin/file-assets/upload`。
   - 上传中或失败时，业务侧把 `upload.variables`（原始 `File`）传给 `<FileUpload selectedFiles={[upload.variables]} />`，由 [file-upload-selection.tsx](../../erp-client/components/ui/file-upload-selection.tsx) 渲染，此时**具备本地图片缩略图与眼睛预览按钮**。
   - 一旦上传成功，表单状态 `evidenceAttachments` 只保留 `{ id, fileName }`，原始 `File` 被丢弃，`selectedFiles` 变回 `[]`；页面转由组件外部手写的 `<ul>`（第 43–101 行）渲染，仅画出一个静态 `FileTextIcon`、文件名和删除按钮，**缩略图与点击预览全部消失**。
2. **下方虚线上传框无法自动收敛**：
   - [FileUpload](../../erp-client/components/ui/file-upload.tsx) 内部存在折叠逻辑：`hasSelection = Boolean(selectedFiles?.length && !activePreview)`，当有已选文件时会自动将虚线拖放区收敛为紧凑的「继续添加 / 更换文件」按钮。
   - 由于业务侧在外部自行渲染已上传列表、传给 `FileUpload` 的 `selectedFiles` 为空，组件误判为「尚无任何文件」，导致下方完整虚线框常驻占位。
3. **同一字段呈现「两张皮」与口径不一致**：
   - 上半区是实线白底 `<ul>`，下半区是虚线灰底 `<FileUpload>`，失败重试按钮又单独挂在更下方（第 138–163 行）；且该组件文案使用 `5 MiB`（第 128 行），与其余业务入口普遍使用的 `5 MB` 口径不一致。

### 1.2 根因分析

全项目「上传与预览分开」由 **1 个合理的架构约束** 与 **2 类可消除的历史债务** 共同造成：

1. **合理的分离边界（应当保留）**：
   - 敏感单据附件与财务凭证不暴露公开静态 URL，必须经受控鉴权接口拉取 `Blob`（如 [file-assets.ts](../../erp-client/features/file-assets/api/file-assets.ts) 中的 `fetchFileAssetPreviewBlob`）。
   - [check-feature-cycles.mjs](../../erp-client/scripts/check-feature-cycles.mjs) 强制校验单向分层边界：**禁止 `components/**` 反向导入 `@/features/*`**，**禁止 `components/form/**` 反向导入 `@/components/business`**。
   - 因此，审批流与详情页中的专业只读材料核验演化出独立的 [UnifiedMaterialViewer](../../erp-client/components/business/unified-material-viewer.tsx)（支持右栏对照 `docked`、全幅灯箱 `dialog`、基于 `pdfjs-dist` 的 [PdfDocumentCanvas](../../erp-client/components/business/pdf-document-canvas.tsx)、缩放、旋转与拖拽），这部分与表单上传解耦是合理的。

2. **不合理的抽象断裂（核心问题）**：
   - [FileUpload](../../erp-client/components/ui/file-upload.tsx)（631 行，超过 28 个 props）内部硬塞了两套互不兼容的半成品预览通道：
     - **通道 A（单图内嵌预览 `preview` / `previewSelectedImage`）**：仅支持**单张图片**，不支持多文件、不支持 PDF、不支持上传中/失败重试状态。
     - **通道 B（本地待提交列表 `selectedFiles: File[]` → `FileUploadSelection`）**：只认浏览器本地 `File` 对象，**无法接住服务端已上传的文件 ID/URL**，也不表达 `uploading` / `uploaded` / `saved` / `error` 多文件状态。
   - 只要业务遇到「即时上传多文件」「编辑重提（已有服务端附件 + 新增本地文件）」「图片与 PDF 混传」「鉴权回调按需加载预览」中的任何一种，就不得不绕开 `FileUpload` 在外部手写列表和预览弹窗。

3. **随之衍生出的碎片化与工程隐患**：
   - **5 套重复的预览弹窗**：`FileUpload` 内置图片 `Dialog`、`FileUploadSelection` 内置 `Dialog`、`MediaListField` 自写 `Dialog`、`product-editor-media.tsx` 内 2 个自写 `Dialog`、以及 `UnifiedMaterialViewer` / `ContractFilePreviewDialog`。
   - **PDF 预览存在兼容性缺陷**：[file-upload-selection.tsx](../../erp-client/components/ui/file-upload-selection.tsx#L137-L142) 与 [media-list-field.tsx](../../erp-client/features/master-data/components/shared/media-list-field.tsx#L341-L347) 使用 `<iframe src={blobUrl} sandbox="" />` 预览 PDF；空 `sandbox=""` 在现代浏览器中容易拦截内置 PDF 插件导致白屏，而仓库已有成熟的同源 `PdfDocumentCanvas`。
   - **同一字段因文件类型产生布局跳变**：[acceptance-evidence-panel.tsx](../../erp-client/features/sales-orders/components/acceptance-evidence-panel.tsx#L194-L232) 同时传入 `previewSelectedImage` 与 `selectedFiles`，导致选中图片时渲染大图框、选中 PDF 时退回列表 + 按钮。
   - **只读看图滥用上传组件**：[supplier-payment-detail-body.tsx](../../erp-client/features/supplier-payables/components/supplier-payment-detail-body.tsx#L445) 与 [supplier-account-record-body.tsx](../../erp-client/features/supplier-payables/pages/components/supplier-account-record-body.tsx#L384) 使用 `<FileUpload readOnly onFilesSelected={() => undefined} />` 纯看图，拖累 `FileUpload` 内部维护大量 `readOnly` 与 `previewActions` 分支。
   - **表单原语与状态原语闲置**：[multi-file-field.tsx](../../erp-client/components/form/multi-file-field.tsx) 全项目 **0 处调用**，而 `InvoiceFilesField`、`RequestDraftGroup`、`PurchasePaymentArrangement`、`SalesReturnCaseCreateDialog` 4 处各自复制粘贴 `Map` 去重、删除与数量上限校验；[attachment.tsx](../../erp-client/components/ui/attachment.tsx) 定义了 5 种状态（`idle` / `uploading` / `processing` / `error` / `done`），但仅被 `FileUploadSelection` 与 `DocumentAttachmentList`（仅合同详情 1 处使用）消费。
   - **详情页体验不一致**：[sales-order-evidence-attachments.tsx](../../erp-client/features/sales-orders/components/sales-order-evidence-attachments.tsx) 仅提供下载按钮，缺少同级别的在线预览入口。

### 1.3 全项目上传与预览组件现状清册

| 层次 / 分类 | 文件路径 | 核心导出 / 用途 | 当前存在的问题 |
| :--- | :--- | :--- | :--- |
| **UI 基础原语** | `erp-client/components/ui/file-upload.tsx` | `FileUpload`、`imagePreviewSource` | 单图 `preview` 与本地 `selectedFiles` 割裂；`readOnly` 看图耦合；仅图片灯箱 |
| **UI 基础原语** | `erp-client/components/ui/file-upload-selection.tsx` | `FileUploadSelection` | 仅认本地 `File[]`；PDF 预览用 `<iframe sandbox="" />` |
| **UI 基础原语** | `erp-client/components/ui/attachment.tsx` | `Attachment` 及子原语 | 定义 5 态但利用率低，多数业务直接手写 `<ul>` |
| **Form 表单原语** | `erp-client/components/form/single-file-field.tsx` | `SingleFileField` | 仅被 `EvidenceUploadField` 与 `PdfUploadField` 复用，不支持图片缩略预览配置 |
| **Form 表单原语** | `erp-client/components/form/multi-file-field.tsx` | `MultiFileField` | **0 处调用**，功能未在业务表单落地 |
| **Form 表单原语** | `erp-client/components/form/evidence-upload-field.tsx` | `EvidenceUploadField` | 被采购/销售额外费用、供应商预存款等 6 处使用，依赖 `SingleFileField` |
| **Form 表单原语** | `erp-client/components/form/pdf-upload-field.tsx` | `PdfUploadField` | 合同导入 1 处使用 |
| **Business 共享** | `erp-client/components/business/attachments.tsx` | `DocumentAttachmentList` | 仅合同详情 1 处使用，上传框与 `AttachmentGroup` 仅做简单上下拼接 |
| **Business 共享** | `erp-client/components/business/invoice-files-field.tsx` | `InvoiceFilesField` | 5 处发票附件使用，重复了 `MultiFileField` 的 `Map` 去重逻辑 |
| **Business 共享** | `erp-client/components/business/unified-material-viewer.tsx` | `UnifiedMaterialViewer`、`MaterialFileList` | 只读对照与灯箱基础设施完善，应作为只读核验标准保留 |
| **Business 共享** | `erp-client/components/business/pdf-document-canvas.tsx` | `PdfDocumentCanvas` | 无任何业务依赖，却放在 `components/business`，导致 `components/ui` 无法复用 |
| **即时上传型** | `erp-client/features/sales-orders/components/sales-order-create-evidence-field.tsx` | `SalesOrderCreateEvidenceField` | 外部手写 `<ul>` + 内部 `FileUpload` 两张皮；上传后丢缩略图与预览；`5 MiB` 混用 |
| **即时上传型** | `erp-client/features/supplier-portal/components/attachments.tsx` | `PortalAttachments` | 进行中队列 `intent.current`、`<FileUpload>` 与 `assetIds` 列表三段分离 |
| **旧新混合型** | `erp-client/features/purchase-payment-requests/components/request-rework-workspace.tsx` | `RequestReworkWorkspace`（第 2692–2836 行） | `keptAttachmentIds`（带「对照」）与 `newFiles` 拆成两套列表 |
| **旧新混合型** | `erp-client/features/master-data/components/shared/media-list-field.tsx` | `MediaListField`（供应商合同/资质 5 处） | 自写 `<ul>`、自写 `Dialog`、`fetchFileAssetPreviewBlob` 与 `<iframe sandbox="" />` |
| **表单暂存多文件** | `erp-client/features/purchase-payment-requests/components/request-draft-group.tsx` | `RequestDraftGroup`（第 445–492 行） | 重复手写 `Map` 去重与移除逻辑 |
| **表单暂存多文件** | `erp-client/features/purchase-orders/components/purchase-payment-arrangement.tsx` | `PurchasePaymentArrangement`（第 1391–1439 行） | 重复手写 `Map` 去重与移除逻辑 |
| **表单暂存多文件** | `erp-client/features/sales-orders/components/sales-return-case-create-dialog.tsx` | 售后创建弹窗（第 2697–2747 行） | 手写截断 `MAX_EVIDENCE_FILES` 与未去重合并 |
| **单图/图文凭证** | `erp-client/features/sales-orders/components/acceptance-evidence-panel.tsx` | `AcceptanceEvidencePanel` | 同时传 `previewSelectedImage` 与 `selectedFiles`，图/PDF 布局割裂；自写全局 `paste` 监听 |
| **单图/图文凭证** | `erp-client/features/purchase-payment-requests/components/request-payment-form.tsx` | `BankRequestPaymentForm`（第 648–699 行） | 直接使用 `FileUpload previewSelectedImage` |
| **单图/图文凭证** | `erp-client/features/supplier-payables/components/allocation-fact-form-card.tsx` | `AllocationFactFormCard`（第 254–287 行） | 直接使用 `FileUpload previewSelectedImage` |
| **单图/图文凭证** | `erp-client/features/fulfillment-operations/components/forms/fulfillment-electronic-form.tsx`、`fulfillment-service-form.tsx`、`fulfillment-task-fields.tsx` | 履约交付/服务凭证 | 直接使用 `FileUpload previewSelectedImage` |
| **单图/图文凭证** | `erp-client/features/sales-orders/components/sales-return-case-action-dialogs.tsx`、`erp-client/features/workspace/components/workspace-sales-return-task.tsx` | 补发/重做凭证 | 单文件选择后走 `FileUploadSelection` |
| **单图/图文凭证** | `erp-client/features/master-data/components/brand/brand-logo-field.tsx`、`erp-client/features/master-data/components/shared/action-dialog-shared.tsx` | 品牌 Logo / 单图字段 | 自管本地 `file` state 拼装 `preview` 与 `selectedImageFile` |
| **导入/专用文件** | `customer-import-dialog.tsx`、`brand-import-dialog.tsx`、`product-import-dialog.tsx`、`supplier-import-dialog.tsx`、`inquiry-import-dialog.tsx`、`supplier-quote-import-dialog.tsx`、`template-upload-dialog.tsx`、`sales-order-create-entry.tsx`、`jd-vop-private-key-field.tsx`、`batch-dialog.tsx` | Excel/DOCX/PDF/私钥选择 | 强依赖特定 `inputId` / `idPrefix`；其中 `inquiry-import-dialog.tsx` 存在 `5 MiB` |
| **只读看图滥用** | `erp-client/features/supplier-payables/components/supplier-payment-detail-body.tsx`、`erp-client/features/supplier-payables/pages/components/supplier-account-record-body.tsx` | `BankReceiptPreview`、`InlineBankReceiptPreview` | 用 `<FileUpload readOnly onFilesSelected={() => undefined} />` 当图片查看器 |
| **只读材料预览** | `financial-file-list.tsx`、`sales-order-evidence-attachments.tsx`、`contract-detail-attachments.tsx`、`contract-file-preview-dialog.tsx` | 财务附件/开单凭证/合同原文 | `SalesOrderEvidenceAttachments` 缺预览入口；合同预览仍独立弹窗 |
| **强交互领域画廊** | `erp-client/features/master-data/components/product/product-editor-media.tsx`、`product-media-section.tsx` | `MediaListEditor`、`ProductBasicMediaRail`、`SkuMainImageField` | 拖拽排序、设首图、手机长图联动预览属合理专用逻辑；但内部自写了 2 个 `Dialog` 与 1 处裸 `<input type="file">` |

---

## 2. 目标架构与分层边界

### 2.1 核心架构原则

> [!IMPORTANT]
> **核心原则**：只读专业材料核验（右栏对照、审批材料灯箱）与表单录入继续保持清晰边界；**同一个表单/编辑字段内部的文件列表、上传态/错误态、缩略图预览与上传触发入口彻底合一**。

1. **严格遵守单向分层铁律**（[check-feature-cycles.mjs](../../erp-client/scripts/check-feature-cycles.mjs)）：
   - `components/ui`：无业务 DTO、无 API 请求、无权限判断，负责上传交互原语、统一项模型、轻量灯箱、只读图片卡与 `PdfDocumentCanvas`。
   - `components/form`：仅依赖 `components/ui` 与 `@tanstack/react-form` 上下文，禁止导入 `components/business` 或 `features/*`。
   - `components/business`：负责专业多材料对照工作台（`UnifiedMaterialViewer` / `MaterialFileList`）、安全扫描状态列表（`DocumentAttachmentList`）与业务文件组合（`InvoiceFilesField`），严禁导入 `features/*`。
   - `features/*`：仅提供 API 上传、受控 `Blob` 拉取回调、权限判断（如 `file_asset:preview`）、表单绑定与会话期本地 `File` 映射。

### 2.2 目标组件分层依赖图

```mermaid
flowchart TD
    subgraph UI["components/ui 层（纯 UI 与浏览器文件原语）"]
        PdfCanvas["PdfDocumentCanvas\n从 business 下沉至 ui"]
        PreviewDialog["FilePreviewDialog\n统一图片与 PDF 灯箱"]
        ImageCard["ImagePreviewCard\n只读单图缩略卡"]
        AttachmentUI["Attachment / AttachmentGroup\n统一状态与操作槽位"]
        SelectionUI["FileUploadSelection\n统一列表项渲染"]
        UploadUI["FileUpload\n统一 items / presentation / allowPaste"]
        PdfCanvas --> PreviewDialog
        PreviewDialog --> SelectionUI
        PreviewDialog --> ImageCard
        AttachmentUI --> SelectionUI
        SelectionUI --> UploadUI
    end

    subgraph Form["components/form 层（TanStack Form 字段原语）"]
        SingleField["SingleFileField / EvidenceUploadField / PdfUploadField"]
        MultiField["MultiFileField\n去重合并 / 数量上限 / 统一校验"]
        SingleField --> UploadUI
        MultiField --> UploadUI
    end

    subgraph Business["components/business 层（纯 UI 业务模式）"]
        MaterialViewer["UnifiedMaterialViewer / MaterialFileList\n右栏对照 docked + 多文件灯箱"]
        DocAttach["DocumentAttachmentList\n安全扫描态附件列表"]
        InvoiceField["InvoiceFilesField\n发票附件业务字段"]
        PdfCanvas --> MaterialViewer
        AttachmentUI --> DocAttach
        UploadUI --> DocAttach
        UploadUI --> InvoiceField
    end

    subgraph Features["features/* 领域层（Query / Mutation / 权限 / 领域适配）"]
        EvidenceCreate["开单凭证上传 / Portal 附件\n会话 File 缓存 + items 合一"]
        MixedAttach["重办工作台 / MediaListField\n旧附件 + 新文件合并 items"]
        ReceiptReadOnly["回单只读预览\nImagePreviewCard"]
        Gallery["商品媒体画廊 MediaListEditor\n保留排序，复用 FilePreviewDialog"]
        UploadUI --> EvidenceCreate
        UploadUI --> MixedAttach
        ImageCard --> ReceiptReadOnly
        PreviewDialog --> Gallery
        MultiField -. "渐进收敛" .-> Features
    end
```

---

## 3. 核心数据模型与交互规范设计

### 3.1 `FileUploadItem` 统一受控模型

在 [file-upload.tsx](../../erp-client/components/ui/file-upload.tsx) 中引入统一受控条目模型 `FileUploadItem`，让本地待提交文件、即时上传中/失败文件、已上传服务端附件、以及编辑态「旧附件 + 新文件」使用完全一致的渲染与交互契约：

```ts
export type FileUploadItemStatus =
    | "pending"    // 本地已选择，待随表单提交/保存上传
    | "uploading"  // 正在上传到服务端
    | "uploaded"   // 已上传到服务端，尚未关联保存到单据
    | "saved"      // 已保存到当前单据
    | "error"      // 本文件上传失败，保留原文件供就地重试

export type FileUploadItem = Readonly<{
    /** 稳定唯一标识（本地文件用 selectedFileKey，服务端文件用 assetId / id） */
    id: string
    /** 展示文件名 */
    name: string
    /** 字节大小；服务端历史文件缺省时可不传 */
    size?: number
    /** MIME 类型（用于区分图片与 PDF 图标及灯箱渲染） */
    mimeType?: string
    /** 统一生命周期状态 */
    status: FileUploadItemStatus
    /** 覆盖默认状态文案（如「已上传 · 尚未保存到单据」「仅供本次授权使用」） */
    statusText?: string
    /** status === "error" 时显示的就地错误提示 */
    errorMessage?: string
    /** 本地原始 File；传入时自动生成并管理缩略图与灯箱 Blob URL */
    file?: File
    /** 可访问的缩略图/图片 URL（如公开 URL 或由调用方拉取的 blob: URL） */
    thumbnailSrc?: string
    /** 自定义预览触发（如右栏「对照」切换或按需调用受控 Blob 弹窗）；不传且有 file/thumbnailSrc 时走内置 FilePreviewDialog */
    onPreview?: () => void
    /** 异步拉取预览 Blob（用于敏感文件点击预览时按需鉴权加载，不提前批量请求） */
    loadPreview?: (signal: AbortSignal) => Promise<Blob>
    /** status === "error" 时的就地重试回调 */
    onRetry?: () => void
    /** 移除该文件（在 readOnly 或未传时隐藏删除按钮） */
    onRemove?: () => void
    /** 自定义预览按钮文案，默认「预览」（重办对照场景可传「对照」） */
    previewLabel?: string
    /** 派生自动化 ID 片段；缺省时对 id 执行 toAutomationIdSegment */
    automationSegment?: string
}>
```

**向后兼容机制（零破坏平滑过渡）**：
- 保留现有的 `selectedFiles?: readonly File[]`、`onFileRemove?: (file: File) => void`、`fileKey?: (file: File) => string`、`selectedDescription?: string` 作为语法糖 props。
- 当未传入 `items` 而传入 `selectedFiles` 时，`FileUpload` 内部自动将每个 `File` 无损映射为 `status: "pending"` 的 `FileUploadItem[]`。
- `items` 与 `selectedFiles` 同时存在时，以 `items` 为准，避免双重渲染。

### 3.2 视觉与交互一体化规则

为 `FileUpload` 增加 `presentation?: "list" | "card" | "tile"`（默认 `"list"`），彻底消除“上面手写列表、下面大虚线框”及“图片/PDF 布局跳变”问题：

| `presentation` | 适用场景 | 空态表现（`items.length === 0`） | 有文件态表现（`items.length > 0`） | 拖放区域行为 |
| :--- | :--- | :--- | :--- | :--- |
| **`list`**（默认） | 多文件凭证、开票附件、导入 Excel/DOCX、重办旧新混合附件、即时上传附件 | 虚线拖放框（支持 `density`: `default` / `compact` / `hero` / `button`） | 由 `AttachmentGroup` 垂直列表展示所有 `items`（含缩略图、状态、预览、重试、删除）；**下方虚线框自动收拢为轻量操作条**（「继续添加」或单文件「更换文件」+ 简洁格式限制提示） | **整块 `FileUpload` 外容器保持监听拖放**；即使已收拢为操作条，拖入新文件仍可直接追加/替换并高亮外框 |
| **`card`** | 单文件强预览凭证（银行回单、验收签收单、现场照片、品牌 Logo） | 虚线拖放框（支持图片 / PDF） | **图片与 PDF 使用统一卡片框架**：图片展示缩略预览图（`object-contain`），PDF 展示文档封面占位卡（PDF 图标 + 文件名 + 页标提示）；底部统一展示状态文案 + 预览放大 / 更换 / 移除操作 | 支持直接拖入新文件覆盖替换 |
| **`tile`** | SKU 主图 1:1 小方格、画廊网格末位添加格 | 1:1 虚线方格 | 1:1 图片缩略图 + 悬停/聚焦遮罩操作（放大 / 更换 / 移除） | 支持拖入覆盖替换 |

> [!TIP]
> 在 `presentation="list"` 有文件态时，单文件与多文件收拢规则应保持一致：
> - **多文件（`multiple = true`）**：展示全部文件列表 + 左下方「继续添加」轻按钮（或 `density="button"`）。
> - **单文件（`multiple = false`）**：展示当前 1 个文件卡片，卡片内或紧邻其旁提供「预览 / 更换 / 移除」，**不再在下方额外挂一个空的大虚线框**；导入类场景若已有流程习惯（如 `selectedFiles` 选完即触发解析），保留「更换文件」触发器与 `#<id>-input` DOM 节点始终挂载。

### 3.3 统一预览灯箱 `FilePreviewDialog` 设计

将 `PdfDocumentCanvas` 从 `components/business/pdf-document-canvas.tsx` 下沉至 `components/ui/pdf-document-canvas.tsx`（原路径保留 1 行 `export * from "@/components/ui/pdf-document-canvas"` 兼容），在此基础上新建 `components/ui/file-preview-dialog.tsx`：

```ts
export type FilePreviewDialogProps = Readonly<{
    open: boolean
    onOpenChange: (open: boolean) => void
    name: string
    description?: React.ReactNode
    mimeType?: string
    /** 本地 File（内部托管 URL.createObjectURL / revokeObjectURL） */
    file?: File | null
    /** 已获取的 Blob（内部托管 ObjectURL 与 PdfDocumentCanvas 渲染） */
    blob?: Blob | null
    /** 已知可访问的图片或文件 URL */
    src?: string
    /** 打开弹窗时按需加载受控 Blob（支持 AbortController 取消与错误重试） */
    loadBlob?: (signal: AbortSignal) => Promise<Blob>
    /** 受控下载回调或新窗口打开开关 */
    onDownload?: () => void
    idPrefix?: string
    closeButtonId?: string
}>
```

关键实现规范：
1. **彻底废除 `<iframe sandbox="" />`**：PDF 预览统一交给下沉后的 `PdfDocumentCanvas`（动态 `import("pdfjs-dist")`，不污染主包首屏体积，使用同源 `/pdfjs/${version}/` 资源），并在工具栏提供缩放与翻页；同时提供「在新窗口打开」兜底（仅对安全 `blob:` URL）。
2. **统一 ObjectURL 生命周期**：所有从 `File` / `Blob` 创建的 `blob:` URL 均在 `FilePreviewDialog`（以及缩略图 Hook）的 `useEffect` cleanup 中调用 `URL.revokeObjectURL`，业务组件不再各自维护 `localPreviewUrlsRef`。
3. **淘汰零散弹窗**：重构完成后，全项目预览弹窗收敛为两套明确分工的组件：
   - **轻量单文件灯箱**：`FilePreviewDialog`（`components/ui/`），服务所有上传控件、图片卡、商品画廊与普通单据字段。
   - **专业多材料对照台**：`UnifiedMaterialViewer`（`components/business/`），服务审批工作台右栏对照、左右分屏与复杂材料清单。

### 3.4 剪贴板粘贴能力 `allowPaste` 下沉

将 [acceptance-evidence-panel.tsx](../../erp-client/features/sales-orders/components/acceptance-evidence-panel.tsx#L117-L153) 中成熟的剪贴板截图粘贴逻辑抽取为 `components/ui` 级 Hook `useClipboardFilePaste` 并暴露为 `FileUpload` 可选属性：

```ts
allowPaste?: boolean
/** 多标签页工作台场景仅在当前活动页签响应粘贴，避免后台表单误捕获 */
respectWorkspaceFrame?: boolean
```

守卫条件保持与现状一致：
- 仅当 `!disabled && !readOnly && allowPaste` 时注册 `window` `paste` 监听。
- 若存在非当前工作作业抽屉的打开态模态框（`[role="dialog"]:not([data-closed])`、`[role="alertdialog"]:not([data-closed])`）则跳过。
- 粘贴到的文件直接走同一套 `selectFiles` 校验链（`fileSelectionError` + `validateFiles`），错误直接落入 `FileUpload` 的 `#${idPrefix}-selection-error` 提示区，不再需要业务侧维护独立的 `pasteError` 状态。

### 3.5 跨页文案与单位口径统一

1. 统一在 [ui-text.ts](../../erp-client/lib/ui-text.ts) 的 `fileUploadText` 中维护跨页状态与动作文案（如补充 `uploading: "正在上传…"`、`uploadFailed: "上传失败 · 可重试原文件"`、`continueAdd: "继续添加"`、`preview: "预览"`）。
2. 全项目文件大小说明文本统一使用 `MB`（与 `formatFileSize` 输出保持一致），清理 `sales-order-create-evidence-field.tsx` 与 `inquiry-import-dialog.tsx` 中的 `MiB` 混用。

---

## 4. 自动化 DOM `id` 与 E2E 兼容红线

遵循 [erp-client/AGENTS.md](../../erp-client/AGENTS.md) 第 6 节约定，重构过程中所有交互节点必须保持稳定、唯一、可读的原生 `id`，严禁破坏现有 `e2e/` 流程测试。

### 4.1 统一派生 `id` 规范

当调用方传入 `idPrefix`（以及可选兼容覆盖 `inputId` / `selectId`）时，`FileUpload` 严格按以下规则派生子节点 `id`：

| 控件角色 | 派生 `id` 规则 | 备注 |
| :--- | :--- | :--- |
| 原生文件输入框 `<input type="file">` | `inputId ?? "${idPrefix}-input"` | **有文件态收拢后仍必须保留在 DOM 中**，确保 Playwright `setInputFiles` 随时可用 |
| 外层拖放容器 | `${idPrefix}-dropzone` | 始终存在，承载拖拽状态 `data-dragging` |
| 选择/添加/更换按钮 | `selectId ?? "${idPrefix}-select"` | 单/多文件有值收敛态时仍挂载于操作按钮上 |
| 列表项预览按钮 | `${idPrefix}-${seg}-preview` | `seg` 为 `item.automationSegment ?? toAutomationIdSegment(item.id)`（单文件无列表前缀冲突时兼容 `${idPrefix}-preview`） |
| 列表项重试按钮 | `${idPrefix}-${seg}-retry` | `status === "error"` 时渲染 |
| 列表项移除按钮 | `${idPrefix}-${seg}-remove` | 单文件 `multiple={false}` 且使用 `selectedFiles` 语法糖时兼容 `${idPrefix}-remove` |
| 预览弹窗关闭按钮 | `${idPrefix}-preview-close` | 透传至 `DialogContent closeButtonId` |
| 校验错误提示节点 | `${idPrefix}-selection-error` | `role="alert"`，关联至 `aria-describedby` |

### 4.2 E2E 强依赖选择器保护清单

经全量扫描 `e2e/` 目录，下列选择器在实施各 Phase 时**必须逐一保持完全一致**：

| 选择器 | 关联 E2E 文件 | 对应前端组件 |
| :--- | :--- | :--- |
| `#sales-orders-create-evidence-input` | `e2e/tests/flow-21-sales-evidence-contract.spec.ts` | `SalesOrderCreateEvidenceField` |
| `#ppr-pay-bank-receipt-input` | `e2e/helpers/payments.ts`、`flow-07`/`33`/`34`/`35`/`36` | `BankRequestPaymentForm` |
| `#ppr-create-attachments` | `e2e/tests/flow-33-purchase-payment-request.spec.ts` | `RequestDraftGroup` |
| `#customer-receivables-session-invoice-files-input` | `e2e/helpers/invoices.ts` | `InvoiceFilesField`（默认 `idPrefix` 暂保留） |
| `#customer-receivables-receipt-files-input` | `e2e/helpers/receipts.ts` | `InvoiceFilesField` |
| `#supplier-payables-invoice-files-input` | `e2e/tests/flow-07-supplier-funds.spec.ts`、`flow-17` | `InvoiceFilesField` |
| `#fulfillment-operations-electronic-form-evidence-input` | `e2e/tests/flow-03-electronic-delivery.spec.ts` | `FulfillmentElectronicForm` / `FulfillmentTaskFields` |
| `#fulfillment-operations-service-form-evidence-input` | `e2e/tests/flow-04-service-fulfillment.spec.ts` | `FulfillmentServiceForm` / `FulfillmentTaskFields` |
| `#template-upload-file-input` | `e2e/tests/flow-29-contract-template.spec.ts` | `TemplateUploadDialog` |
| `#sales-inquiry-import-file-input` | `bg-task-adversarial.spec.ts`、`bg-task-bezier-delivery.spec.ts`、`bg-task-display-guidance.spec.ts` | `InquiryImportDialog` |
| `#contracts-list-upload-input` | `e2e/tests/bg-task-bezier-delivery.spec.ts` | `ContractsListPage` |
| `#product-import-file`、`#brand-import-file`、`#supplier-import-file`、`#customers-import-file` | `flow-22-master-data-import.spec.ts`、`bg-task-*` | 四类主数据导入弹窗（注意 `inputId` 覆盖） |

---

## 5. 分阶段实施路线与改动清册

重构按 **4 个渐进阶段** 推进，每个阶段均可独立合并、独立通过静态门禁与 E2E 验收。

### Phase 1：底层原语升级与 PDF 预览下沉（零破坏兼容）

**目标**：建立统一的 `FileUploadItem` 模型与 `FilePreviewDialog` / `ImagePreviewCard` 原语，保持存量 30+ 处调用零改动可用。

| 动作 | 文件路径 | 具体变更内容 |
| :--- | :--- | :--- |
| **移动下沉** | `erp-client/components/ui/pdf-document-canvas.tsx`（新增）<br/>`erp-client/components/business/pdf-document-canvas.tsx`（改） | 将 `PdfDocumentCanvas` 完整移至 `components/ui/`；`business` 原文件改为 1 行 re-export，保证既有导入不断裂 |
| **新增组件** | `erp-client/components/ui/file-preview-dialog.tsx` | 新建统一单文件灯箱：图片自适应查看 + PDF 走 `PdfDocumentCanvas`，托管 `File` / `Blob` / `loadBlob` 与 `ObjectURL` 清理，废除 `<iframe sandbox="" />` |
| **新增组件** | `erp-client/components/ui/image-preview-card.tsx` | 新建极轻量只读图片缩略卡片，支持点击唤起 `FilePreviewDialog`、`loading` / `error` 状态显示与 `idPrefix` 派生 |
| **升级** | `erp-client/components/ui/attachment.tsx` | 对齐 `uploading` / `error` / `done` / `idle` 视觉细节，增强缩略图点击触发与禁用态表达 |
| **升级** | `erp-client/components/ui/file-upload-selection.tsx` | 从仅支持 `File[]` 升级为渲染 `FileUploadItem[]`，内置 Spinner（上传中）、内联错误与重试按钮、以及 `FilePreviewDialog` 触发 |
| **升级** | `erp-client/components/ui/file-upload.tsx` | 新增 `items`、`presentation`（`"list" \| "card" \| "tile"`）、`allowPaste`、`respectWorkspaceFrame`；旧 `selectedFiles` 自动映射为 `items`；有 `items` 时下方虚线框自动收拢为紧凑操作条且外框仍支持拖放；单文件 `card` 形态支持 PDF 统一卡片预览 |
| **文案补充** | `erp-client/lib/ui-text.ts` | 在 `fileUploadText` 补齐统一上传态、失败重试试传、继续添加等跨页常量 |

**Phase 1 验收标准**：
- 存量所有上传入口视觉与功能无回归；`FileUploadSelection` 点击 PDF 预览不再使用 `<iframe sandbox="" />`，改为 `PdfDocumentCanvas` 分页画布渲染。
- 通过 `npm run lint`、`npm run lint:feature-cycles`、`npm run lint:ui-theme`、`npm run format:check`、`npx tsc --noEmit`。

---

### Phase 2：高痛点样板迁移与只读看图剥离

**目标**：解决截图所示的开单凭证割裂问题，补齐销售单详情凭证在线预览，并剥离 `FileUpload` 的 `readOnly` 只读看图滥用。

| 动作 | 文件路径 | 具体变更内容 |
| :--- | :--- | :--- |
| **重构** | `erp-client/features/sales-orders/components/sales-order-create-evidence-field.tsx`<br/>`erp-client/features/sales-orders/hooks/use-sales-order-evidence.ts` | 使用组件级 `Map<string, File>` 记住本次会话刚上传的原文件（若未命中则按需调用 `fetchFileAssetPreviewBlob`）；将「已上传凭证 + 上传中文件 + 失败文件」统一组装为 `FileUpload items` 传入；**删除外部手写 `<ul>` 与独立重试区**；上传成功后保留图片缩略图与点击预览，下方大框收拢为「继续添加」按钮；文案 `5 MiB` 统一为 `5 MB` |
| **补齐预览** | `erp-client/features/sales-orders/components/sales-order-evidence-attachments.tsx` | 接入 `MaterialFileList` + `UnifiedMaterialViewer`（或复用受控下载/预览接口），让归档销售单详情页的开单凭证同样支持在线预览（图片/PDF）与下载 |
| **剥离滥用** | `erp-client/features/supplier-payables/components/supplier-payment-detail-body.tsx`<br/>`erp-client/features/supplier-payables/pages/components/supplier-account-record-body.tsx` | 将 `BankReceiptPreview` 与 `InlineBankReceiptPreview` 中的 `<FileUpload readOnly onFilesSelected={() => undefined} />` 替换为 `ImagePreviewCard`，保留既有 `idPrefix` |
| **重构** | `erp-client/features/supplier-portal/components/attachments.tsx` | 将“进行中/待确认队列 `intent.current` + `FileUpload` + 已关联 `assetIds` 列表”合并为统一的 `FileUpload items`（保留幂等命令与 `PortalCommandConflict` 冲突恢复条） |

**Phase 2 验收标准**：
- 销售单无合同建单上传凭证后，在同一个控件框内直接展示图片缩略图/PDF 图标、状态文案、眼睛预览与删除按钮，下方大虚线框自动收起，支持点击放大预览与拖拽继续添加。
- E2E `flow-21-sales-evidence-contract.spec.ts`、`flow-07-supplier-funds.spec.ts` 全通过。

---

### Phase 3：混合附件、图文混传与权限预览收敛

**目标**：统一「旧附件 + 新文件」混合编辑体验，消除图片/PDF 布局跳变，删除散落的私有预览弹窗。

| 动作 | 文件路径 | 具体变更内容 |
| :--- | :--- | :--- |
| **重构** | `erp-client/features/purchase-payment-requests/components/request-rework-workspace.tsx` | 将 `keptAttachmentIds`（提供 `onPreview: () => onSelectFile?.(fileId)`，按钮文案为「对照」）与 `newFiles`（`status: "pending"`，本地可点击灯箱预览）合并进同一个 `FileUpload items`；保留「已标记移除 N 份原附件 / 恢复原附件」撤销条 |
| **重构** | `erp-client/features/master-data/components/shared/media-list-field.tsx` | 接入 `FileUpload items` + `FilePreviewDialog`；删除自写 `<ul>`、自写 `Dialog`、自写 `localPreviewUrlsRef` 与 `<iframe sandbox="" />`；保留 `file_asset:preview` 权限校验与 `fileNameConflictError` 重名校验 |
| **重构** | `erp-client/features/sales-orders/components/acceptance-evidence-panel.tsx` | 迁移为 `<FileUpload presentation="card" allowPaste respectWorkspaceFrame ... />`；删除组件内手写 `window.addEventListener("paste", ...)` 与 `pasteError` 状态；确保上传图片和上传 PDF 在同一卡片框架内稳定切换不跳变 |
| **微调** | `erp-client/features/purchase-payment-requests/components/request-payment-form.tsx`、`allocation-fact-form-card.tsx`、`fulfillment-electronic-form.tsx`、`fulfillment-service-form.tsx`、`fulfillment-task-fields.tsx`、`brand-logo-field.tsx`、`action-dialog-shared.tsx` | 统一显式使用 `presentation="card"`（或通过 `SingleFileField` 新增 `presentation` / `previewSelectedImage` 透传），消除对旧双通道 props 的隐式依赖 |

**Phase 3 验收标准**：
- 验收签收上传图片或 PDF 均在同一卡片内稳定呈现，`Ctrl/⌘+V` 粘贴截图工作正常。
- 供应商资质/合同附件与驳回重办附件列表全部合入 `FileUpload`，无 `<iframe sandbox="" />` 残留。
- E2E `flow-03`、`flow-04`、`flow-15`、`flow-33`、`flow-38` 全通过。

---

### Phase 4：表单层收敛、画廊灯箱统一与收尾清理

**目标**：启用 `MultiFileField` 消除多文件样板代码，统一商品画廊灯箱，清理废弃兼容分支并更新文档。

| 动作 | 文件路径 | 具体变更内容 |
| :--- | :--- | :--- |
| **启用收敛** | `erp-client/components/form/multi-file-field.tsx`<br/>`erp-client/components/business/invoice-files-field.tsx`<br/>`erp-client/features/purchase-payment-requests/components/request-draft-group.tsx`<br/>`erp-client/features/purchase-orders/components/purchase-payment-arrangement.tsx`<br/>`erp-client/features/sales-orders/components/sales-return-case-create-dialog.tsx` | 提取纯函数 `mergeSelectedFiles`（`erp-client/lib/file-selection.ts`），并将上述多处表单中重复的 `Map` 去重、删除与数量限制逻辑统一收敛至 `MultiFileField` 或共享 helper；保留 `InvoiceFilesField` 默认 `idPrefix` 直至全 E2E 与调用方迁移完成 |
| **画廊收口** | `erp-client/features/master-data/components/product/product-editor-media.tsx` | 保留 `MediaListEditor` 与 `ProductBasicMediaRail` 的拖拽排序、设首图、手机长图联动能力，**仅将内部 2 处自写放大 `Dialog` 替换为 `FilePreviewDialog`** |
| **死分支清理** | `erp-client/components/ui/file-upload.tsx` | 检查并移除已无外部依赖的 `readOnly` 纯看图冗余分支，精简组件内部状态复杂度 |
| **文档同步** | `erp-client/components/business/README.md` | 更新 `components/ui`、`components/form`、`components/business` 上传与预览组件选型表，明确「表单上传用 `FileUpload` / `SingleFileField` / `MultiFileField`，只读看图用 `ImagePreviewCard`，专业材料对照用 `UnifiedMaterialViewer`」 |

**Phase 4 验收标准**：
- `MultiFileField` 在业务侧形成实际复用，消除 4 处重复的多文件合并代码。
- 全项目预览弹窗仅保留 `FilePreviewDialog` 与 `UnifiedMaterialViewer`（及合同专用分页组件 `ContractFilePreviewDialog`）。

---

## 6. 非目标、风险控制与验收门禁

### 6.1 明确非目标（Out of Scope）

1. **不修改 Rust 后端 API**：不改动 `/admin/file-assets/*` 及各业务域附件接口的上传、下载、鉴权与存储契约。
2. **不重写商品详情页业务画廊**：`MediaListEditor` 与 `MobileDetailPreview` 的拖拽排序、设首图和手机长图联动预览逻辑已贴合商品运营场景，仅统一灯箱弹窗，不做无收益重写。
3. **不新增前端单元测试**：遵守 [erp-client/AGENTS.md](../../erp-client/AGENTS.md) 第 8 节规范，不在 `erp-client` 新增 vitest/`*.test.*` 文件。
4. **不修改 E2E 测试脚本中的业务断言与选择器**：以兼容既有 `e2e/` 选择器为硬约束。

### 6.2 关键风险与缓解措施

| 风险项 | 潜在影响 | 缓解策略 |
| :--- | :--- | :--- |
| **E2E DOM `id` 变动导致定位失败** | `setInputFiles` / 点击移除按钮报错 | 严格执行第 4 节映射表；有文件态收敛后 `<input type="file">` 始终保留在 DOM 中且 `id` 不变 |
| **ObjectURL 内存泄漏** | 连续选图或反复开关灯箱后内存增长 | 统一在 `FilePreviewDialog` 与 `FileUploadSelection` 的 `useEffect` cleanup 中 `revokeObjectURL`；组件卸载或文件移除时同步清理 `Map<assetId, File>` |
| **`pdfjs-dist` 影响首屏打包体积** | 页面初始 JS bundle 增大 | `PdfDocumentCanvas` 保持在 `useEffect` 内异步 `import("pdfjs-dist")`，且仅在打开 PDF 预览时挂载渲染 |
| **误触分层依赖门禁** | `lint:feature-cycles` 报错 | Phase 1 率先将 `PdfDocumentCanvas` 下沉至 `components/ui`，`components/ui` 严格不导入 `components/business` 与 `features/*` |

### 6.3 每次提交必过检查清单

```bash
# 1. 前端静态检查、主题门禁、分层依赖门禁与类型检查
cd erp-client
npm run lint
npm run lint:feature-cycles
npm run lint:ui-theme
npm run format:check
npx tsc --noEmit
```

**关联 E2E 核心回归范围**（视改动阶段执行对应 flow）：
- 开单凭证上传与详情查看：`flow-21-sales-evidence-contract.spec.ts`
- 付款与银行回单：`flow-07-supplier-funds.spec.ts`、`flow-33-purchase-payment-request.spec.ts`、`flow-34`、`flow-35`、`flow-36`
- 履约与客户签收：`flow-03-electronic-delivery.spec.ts`、`flow-04-service-fulfillment.spec.ts`、`flow-15-sales-return.spec.ts`、`flow-38-sales-return-bpm-split.spec.ts`
- 合同模板与批量导入：`flow-29-contract-template.spec.ts`、`flow-22-master-data-import.spec.ts`
