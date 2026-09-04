package services

type ChatService struct{}

func NewChatService() *ChatService {
	return &ChatService{}
}

func (c *ChatService) GetAll() []string {
	return []string{"This one is from wails!"}
}
