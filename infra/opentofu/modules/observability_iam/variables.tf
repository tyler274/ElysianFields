variable "project_id" {
  description = "GCP project ID."
  type        = string
}

variable "environment" {
  description = "Deployment environment label."
  type        = string
}

variable "github_repository" {
  description = "GitHub repository in owner/repo format for OIDC Workload Identity Federation."
  type        = string
}

variable "github_repository_id" {
  description = "Optional immutable numeric GitHub repository ID for OIDC binding."
  type        = string
  default     = ""
}

variable "downloads_bucket_name" {
  description = "Optional downloads GCS bucket name for scoped deployer objectAdmin IAM."
  type        = string
  default     = ""
}

variable "artifact_repository_id" {
  description = "Optional Artifact Registry repository ID for scoped deployer writer IAM."
  type        = string
  default     = ""
}

variable "region" {
  description = "GCP region for scoped Artifact Registry IAM bindings."
  type        = string
  default     = "us-central1"
}

variable "gemini_api_key_secret_id" {
  description = "Secret Manager secret ID storing GEMINI_API_KEY."
  type        = string
}

variable "enable_gemini_secret_access" {
  description = "Grant runtime SA access to GEMINI_API_KEY only when ai_backend is gemini_api."
  type        = bool
  default     = false
}
