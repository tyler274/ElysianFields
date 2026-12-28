variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "region" {
  description = "Cloud Run v2 region."
  type        = string
}

variable "service_name" {
  description = "Cloud Run v2 service name."
  type        = string
}

variable "container_image" {
  description = "Container image URI for ef-ws-multiplayer-gateway."
  type        = string
}

variable "service_account_email" {
  description = "Least-privilege runtime service account email."
  type        = string
}

variable "starter_tier_mode" {
  description = "When true, clamps effective max_instance_count to 1."
  type        = bool
  default     = true
}

variable "min_instance_count" {
  description = "Minimum warm instances (0 enables scale-to-zero)."
  type        = number
  default     = 0
}

variable "max_instance_count" {
  description = "Requested maximum instances."
  type        = number
  default     = 1
}

variable "downloads_base_url" {
  description = "HTTPS base URL exported as EF_DOWNLOADS_BASE_URL."
  type        = string
}

variable "ai_backend" {
  description = "AI backend mode exported as EF_AI_BACKEND."
  type        = string
  default     = "offline_fallback"
}

variable "gemini_api_key_secret_id" {
  description = "Secret Manager secret ID storing GEMINI_API_KEY."
  type        = string
}

variable "gemini_secret_version" {
  description = "Explicit numeric Secret Manager version for GEMINI_API_KEY (no floating latest)."
  type        = string
  default     = "1"
}

variable "local_llm_endpoint_url" {
  description = "Optional internal/HTTPS endpoint for local L4 GPU LLM service."
  type        = string
  default     = ""
}

variable "allow_unauthenticated" {
  description = "Opt-in toggle granting roles/run.invoker to allUsers for public web/WebSocket access (defaults false)."
  type        = bool
  default     = false
}

variable "labels" {
  description = "Resource labels."
  type        = map(string)
  default     = {}
}
