import { z } from "zod";

export const CutoutModeSchema = z.enum(["auto_border", "chroma_key", "luma_key"]);

export const CutoutOptsSchema = z
  .object({
    mode: CutoutModeSchema,
    tolerance: z.number().int().min(0).max(200),
    feather: z.number().int().min(0).max(16),
    key_hex: z.string().regex(/^#[0-9a-fA-F]{6}$/),
  })
  .strict();

export const ProductOptsSchema = z
  .object({
    square: z.boolean(),
    margin_pct: z.number().int().min(0).max(30),
    rotate_deg: z.union([z.literal(0), z.literal(90), z.literal(180), z.literal(270)]),
    bg_hex: z.string().min(1),
  })
  .strict();

export const RemoveBgReqSchema = z
  .object({
    image_base64: z.string().min(1),
    model_id: z.string().nullable().optional(),
    cutout: CutoutOptsSchema,
    product: ProductOptsSchema,
  })
  .strict();

export const ModelStatusSchema = z
  .object({
    id: z.string().min(1),
    group: z.string().min(1),
    label: z.string().min(1),
    size_label: z.string().min(1),
    specialty: z.string().min(1),
    speed_tier: z.string().min(1),
    downloaded: z.boolean(),
    loaded: z.boolean(),
    size_bytes: z.number().int().nonnegative(),
  })
  .strict();

export const ProgressSnapshotSchema = z
  .object({
    phase: z.enum(["idle", "downloading", "importing", "inferring"]),
    label: z.string(),
    percent: z.number().int().min(0).max(100),
    detail: z.string(),
  })
  .strict();

export const RemoveBgRespSchema = z
  .object({
    image_base64: z.string().startsWith("data:image/png;base64,"),
    stats: z.object({
      width: z.number().int().positive(),
      height: z.number().int().positive(),
      fg_pixels: z.number().int().nonnegative(),
      fg_ratio_pct: z.number().int().min(0).max(100),
    }),
    elapsed_ms: z.number().int().nonnegative(),
    engine: z.string().min(1),
  })
  .strict();

export type RemoveBgReq = z.infer<typeof RemoveBgReqSchema>;
export type RemoveBgResp = z.infer<typeof RemoveBgRespSchema>;
