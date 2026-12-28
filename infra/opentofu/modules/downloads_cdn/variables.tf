variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "location" {
  description = "GCS bucket location."
  type        = string
}

variable "bucket_name" {
  description = "Globally unique GCS bucket name for client bundles."
  type        = string
}

variable "public_read" {
  description = "Opt-in toggle allowing public read access to released client bundles."
  type        = bool
  default     = false
}

variable "cors_origins" {
  description = "Allowed CORS origins for WASM/asset downloads."
  type        = list(string)
  default     = ["https://example.invalid"]
}

variable "enable_cloud_cdn" {
  description = "Provision an optional Cloud CDN backend bucket."
  type        = bool
  default     = false
}

variable "labels" {
  description = "Resource labels."
  type        = map(string)
  default     = {}
}
